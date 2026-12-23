import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { actionsV1, commandsV1, type ActionEntry, type ActionRunParams, type ActionRunResult, type ActionScheduleEntry, type ActionScheduleInput, type ActionSummaryInfo, type CommandItem } from "@fuyu/plugin-services";
import { nextOccurrences } from "../../../src/desktop/ui/features/actions/schedule.ts";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { I18nProvider, LOCALE_STORAGE_KEY, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { checkAction } from "../../../packages/plugin-market/src/actions/index.mjs";

const locale = document.documentElement.lang === "en" ? "en" : "zh-CN";
const savedLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
localStorage.setItem(LOCALE_STORAGE_KEY, locale);
window.addEventListener("beforeunload", () => {
  if (savedLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
  else localStorage.setItem(LOCALE_STORAGE_KEY, savedLocale);
});
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true, isTauri: true });
let seed = 1;
Math.random = () => { seed = (seed * 16807) % 2147483647; return (seed - 1) / 2147483646; };
mockIPC((command) => {
  if (command === "get_platform_support") return { os: "windows", unsupported: [], devBuild: false };
  return null;
});

const { windowServices } = await import("../../../src/desktop/ui/features/plugin-kernel/services");
const { ActionsPage } = await import("../../../src/desktop/ui/features/actions/settings/ActionsPage");
const t = TRANSLATIONS[locale].settings.actions;

type Doc = Record<string, unknown> & { id: string };
const docs = new Map<string, Doc>();
const enabled = new Map<string, boolean>();
const saves: Doc[] = [];
const runs: ActionRunParams[] = [];
const toggles: { id: string; enabled: boolean }[] = [];
const schedules = new Map<string, ActionScheduleEntry>();
const scheduleRuns: string[] = [];
let schedulesUnreadable = false;
let stateUnreadable = false;
let nextScheduleSeq = 1;

const entryOf = (doc: Doc): ActionEntry => {
  const check = checkAction(doc);
  if (!check.ok) throw Object.assign(new Error("the action is not valid"), { code: "invalid", data: { errors: check.errors } });
  const summary = check.summary as unknown as ActionSummaryInfo;
  return { id: doc.id, doc, summary, available: true, enabled: enabled.get(doc.id) ?? true, imported: null, revoked: null, missingSecrets: summary.secrets.length > 0 ? [...summary.secrets] : [], command: doc.keybinding ? `text:${doc.id}` : null };
};
const addDoc = (doc: Doc) => docs.set(doc.id, doc);
addDoc({ format: 1, id: "local/ghsearch", title: { "zh-CN": "用 GitHub 搜", en: "Search GitHub" }, keybinding: "Ctrl+Alt+G", accepts: { input: "text" }, steps: [{ type: "openUrl", url: "https://github.com/search?q={{input|url}}" }] });
addDoc({ format: 1, id: "local/aisumm01", title: { "zh-CN": "让 AI 总结", en: "Summarize with AI" }, description: { "zh-CN": "总结成一句话", en: "One line summary" }, accepts: { input: "text" }, steps: [{ type: "ai", task: "summarize", text: "{{input}}" }, { type: "show", text: "{{prev}}", actions: ["copy"] }] });
addDoc({ format: 1, id: "@someone/shout", version: "1.0.0", engines: { fuyu: ">=0.8.0" }, title: { "zh-CN": "大写", en: "Shout" }, description: { "zh-CN": "转成大写", en: "Uppercase it" }, accepts: { input: "text" }, steps: [{ type: "transform", op: "upper", text: "{{input}}" }, { type: "copy", text: "{{prev}}" }] });
enabled.set("local/aisumm01", false);

const commands: CommandItem[] = [{ pluginId: "actions", pluginName: null, id: "text:local/ghsearch", title: { "zh-CN": "动作：用 GitHub 搜", en: "Action: Search GitHub" }, defaultKeybinding: "Ctrl+Alt+G", keybinding: "Ctrl+Alt+G", active: true, conflicts: [] }];
windowServices.provide(commandsV1, { list: () => ({ items: commands }), run: () => null, setKeybinding: () => ({ items: commands }), view: () => { throw new Error("no command views here"); }, action: () => { throw new Error("no command views here"); }, closeView: () => ({ closed: false }) });

const listed = () => ({ actions: [...docs.values()].map(entryOf), broken: [{ file: "old.fuyu-action.json", id: null, errors: [{ path: "steps", message: "must have 1 to 20 steps" }] }] });

let confirmed = false;
let asksForNumber = false;
let saveGate: Promise<void> | null = null;
let openSaveGate = () => {};
const provider = windowServices.provide(actionsV1, {
  list: () => {
    if (stateUnreadable) throw Object.assign(new Error("unreadable"), { code: "state-unreadable" });
    return listed();
  },
  get: ({ id }) => entryOf(docs.get(id)!),
  save: async ({ doc }) => {
    await saveGate;
    const entry = entryOf(doc as Doc);
    saves.push(doc as Doc);
    addDoc(doc as Doc);
    queueMicrotask(() => provider.emit("changed", { ids: [entry.id] }));
    return entry;
  },
  remove: ({ id }) => ({ removed: docs.delete(id) }),
  setRevoked: ({ id }) => entryOf(docs.get(id)!),
  setEnabled: ({ id, enabled: on }) => {
    toggles.push({ id, enabled: on });
    enabled.set(id, on);
    queueMicrotask(() => provider.emit("changed", { ids: [id] }));
    return entryOf(docs.get(id)!);
  },
  run: (params): ActionRunResult => {
    runs.push(params);
    const base: ActionRunResult = { runId: params.runId ?? "r", actionId: params.id, state: "done", output: null, shown: [], ai: null, error: null };
    if (asksForNumber && !params.params) return { ...base, state: "needs-params", params: [{ id: "ratio", label: "Ratio", type: "number", default: 2 }] };
    if (params.id === "local/aisumm01" && !params.confirmed && !confirmed) {
      return { ...base, state: "needs-confirm", input: params.input, confirm: { risk: "medium", reason: "first", content: "shown-1", sentences: [{ "zh-CN": "会把你的文字交给 AI", en: "Gives your text to AI" }], commands: [], typed: [] } };
    }
    if (params.id === "local/aisumm01") {
      confirmed = true;
      return { ...base, output: "一句话", shown: [{ text: { "zh-CN": "一句话", en: "One line" }, actions: ["copy"] }], ai: { local: false }, trace: [{ step: 1, top: 1, type: "ai", ok: true, output: "一句话", ms: 820 }, { step: 2, top: 2, type: "show", ok: true, output: null, ms: 1 }] };
    }
    return { ...base, trace: [{ step: 1, top: 1, type: "openUrl", ok: true, output: null, ms: 12 }] };
  },
  cancel: () => ({ canceled: false }),
  secrets: () => ({ names: [], missing: [] }),
  setSecret: () => ({ names: [], missing: [] }),
  removeSecret: () => ({ names: [], missing: [] }),
  listSchedules: () => {
    if (schedulesUnreadable) throw Object.assign(new Error("unreadable"), { code: "schedules-unreadable" });
    return { schedules: [...schedules.values()] };
  },
  saveSchedule: ({ schedule }: { schedule: ActionScheduleInput }) => {
    const id = schedule.id ?? `sch_${nextScheduleSeq++}`;
    const existing = schedules.get(id);
    const now = Date.now();
    const entry: ActionScheduleEntry = {
      id,
      actionId: schedule.actionId,
      enabled: (schedule.enabled ?? true) && !(schedule.trigger.kind === "once" && schedule.trigger.runAt <= now),
      trigger: schedule.trigger,
      catchUpMissed: schedule.catchUpMissed ?? false, notifyOnFailure: schedule.notifyOnFailure ?? true,
      ...(schedule.input ? { input: schedule.input } : {}),
      createdAt: existing?.createdAt ?? now, updatedAt: now,
      lastRun: existing?.lastRun ?? null,
      nextRuns: (schedule.enabled ?? true) ? nextOccurrences(schedule.trigger, now, 3) : [],
      actionAvailable: docs.has(schedule.actionId) && (enabled.get(schedule.actionId) ?? true),
    };
    schedules.set(id, entry);
    queueMicrotask(() => provider.emit("changed", { ids: [schedule.actionId] }));
    return entry;
  },
  removeSchedule: ({ id }) => {
    const removed = schedules.delete(id);
    queueMicrotask(() => provider.emit("changed", { ids: [] }));
    return { removed };
  },
  runSchedule: ({ id }) => {
    scheduleRuns.push(id);
    const current = schedules.get(id);
    if (current) {
      schedules.set(id, { ...current, lastRun: { at: Date.now(), scheduledAt: null, state: "done", error: null, catchUp: false } });
      queueMicrotask(() => provider.emit("changed", { ids: [current.actionId] }));
    }
    return { runId: "sch-run", actionId: current?.actionId ?? id, state: "done" as const, output: "ok", shown: [], ai: null, error: null };
  },
});

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 40) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const until = async (ready: () => unknown, label: string) => {
  for (let i = 0; i < 80; i += 1) {
    if (ready()) return;
    await settle(50);
  }
  throw new Error(`timed out waiting for ${label}`);
};
const click = (element: Element | null | undefined) => act(async () => { if (!element) throw new Error("missing element to click"); (element as HTMLElement).click(); });
const setValue = (element: Element | null | undefined, value: string) =>
  act(async () => {
    if (!element) throw new Error("missing field");
    const proto = element instanceof HTMLSelectElement ? HTMLSelectElement.prototype : element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(element, value);
    element.dispatchEvent(new Event(element instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  });
const choose = async (scope: Element, label: string, value: string) => {
  await click(scope.querySelector(`[role='combobox'][aria-label='${label}']`));
  await click(scope.querySelector(`[role='option'][data-value='${value}']`));
};

const gallery = document.getElementById("gallery")!;
const stage = (name: string, narrow = false) => {
  const element = document.createElement("section");
  element.className = `settings-stage gallery__stage${narrow ? " gallery__stage--narrow" : ""}`;
  element.dataset.stage = name;
  gallery.append(element);
  const root = createRoot(element);
  return {
    element,
    render: () =>
      act(async () => {
        root.render(
          <StrictMode>
            <I18nProvider>
              <ActionsPage />
            </I18nProvider>
          </StrictMode>,
        );
      }),
  };
};
const overflowing = (scope: Element) =>
  [...scope.querySelectorAll<HTMLElement>(".actions-btn, .actions-tag, .actions-template, .actions-step__head, .actions-editor__bar")].filter((element) => element.scrollWidth > element.clientWidth + 1 || element.getBoundingClientRect().right > scope.getBoundingClientRect().right + 1);

try {
  const list = stage("list");
  await list.render();
  await until(() => list.element.querySelector("[data-action-id='local/ghsearch']"), "the list");
  const rows = list.element.querySelectorAll("[data-action-id]");
  check(rows.length === 3 && list.element.querySelector("[data-broken='old.fuyu-action.json']"), "List: local and market actions are rows, and an unreadable file is listed with why");
  check(list.element.querySelector("[data-action-id='@someone/shout'] [data-action='edit']")?.textContent === t.view, "A market action is opened read-only (View, not Edit)");
  check(list.element.querySelector("[data-action-id='local/ghsearch'] .actions-kbd")?.textContent?.includes("G"), "A row shows its shortcut");
  stateUnreadable = true;
  provider.emit("changed", { ids: [] });
  await until(() => [...list.element.querySelectorAll("[role='alert']")].some((alert) => alert.textContent === t.stateUnreadable), "the unreadable state notice");
  check(!list.element.querySelector("[data-action-id]") && !list.element.textContent?.includes(t.empty), "List: while the state is unreadable no action is shown as on, nor as missing");
  stateUnreadable = false;
  provider.emit("changed", { ids: [] });
  await until(() => list.element.querySelector("[data-action-id='local/ghsearch']"), "the list after the state can be read again");
  const off = list.element.querySelector("[data-action-id='local/aisumm01']");
  check(off?.getAttribute("data-enabled") === "false", "A turned-off action shows as off");
  await click(off?.querySelector("[role='switch'], input[type='checkbox']"));
  await until(() => toggles.length === 1, "setEnabled");
  check(toggles[0].id === "local/aisumm01" && toggles[0].enabled === true, "Its switch calls setEnabled");
  await until(() => list.element.querySelector("[data-action-id='local/aisumm01']")?.getAttribute("data-enabled") === "true", "the row to turn on");

  schedulesUnreadable = true;
  provider.emit("changed", { ids: [] });
  await until(() => [...list.element.querySelectorAll("[role='alert']")].some((alert) => alert.textContent === t.schedule.unreadable), "the unreadable schedules notice");
  check(!list.element.textContent?.includes(t.schedule.empty), "Schedule: unreadable schedules are not shown as an empty list");
  schedulesUnreadable = false;
  provider.emit("changed", { ids: [] });
  await until(() => list.element.textContent?.includes(t.schedule.empty), "the schedules after they can be read again");
  const addScheduleButton = [...list.element.querySelectorAll<HTMLButtonElement>(".settings-link-button")].find((button) => button.textContent?.includes(t.schedule.add));
  await click(addScheduleButton);
  await until(() => list.element.querySelector("[data-schedule-editor='true']"), "the schedule editor");
  const cronTab = [...list.element.querySelectorAll<HTMLButtonElement>("[data-schedule-editor='true'] button")].find((button) => button.textContent === t.schedule.kinds.cron);
  await click(cronTab);
  const cronInput = list.element.querySelector<HTMLInputElement>("[data-schedule-cron='true']")!;
  await setValue(cronInput, "bad cron");
  check(list.element.querySelector("[data-schedule-editor='true'] [role='alert']") && list.element.querySelector<HTMLButtonElement>("[data-action='save-schedule']")!.disabled, "Schedule: invalid Cron shows an error and locks Save");
  await setValue(cronInput, "0 9 * * 1-5");
  check(list.element.querySelectorAll("[data-schedule-preview='true'] li").length === 3, "Schedule: valid Cron previews the next 3 runs");
  await click(list.element.querySelector("[data-action='save-schedule']"));
  await until(() => list.element.querySelector("[data-schedule-id]"), "the saved schedule row");
  await click(list.element.querySelector("[data-action='run-schedule']"));
  await until(() => scheduleRuns.length === 1, "runSchedule");
  check(list.element.querySelector("[data-schedule-id]")?.textContent?.includes(t.schedule.states.done), "Schedule: running now updates the last-run state");
  await click(list.element.querySelector("[data-schedule-id] [data-action='edit-schedule']"));
  await until(() => list.element.querySelector("[data-schedule-editor='true']"), "the editor of the saved schedule");
  await click(list.element.querySelector("[data-schedule-id] [role='switch'], [data-schedule-id] input[type='checkbox']"));
  await until(() => list.element.querySelector("[data-schedule-id]")?.getAttribute("data-enabled") === "false", "the schedule to turn off");
  await setValue(list.element.querySelector("[data-schedule-cron='true']"), "0 10 * * 1-5");
  await click(list.element.querySelector("[data-action='save-schedule']"));
  await until(() => !list.element.querySelector("[data-schedule-editor='true']"), "the edited schedule to save");
  const edited = [...schedules.values()][0];
  check(edited.trigger.kind === "cron" && edited.trigger.expr === "0 10 * * 1-5" && edited.enabled === false, "Schedule: switched off while its editor is open, it stays off after Save");
  schedules.set(edited.id, { ...edited, trigger: { kind: "once", runAt: 60_000 }, enabled: false, offBy: "missed", nextRuns: [] });
  await act(async () => { await provider.emit("changed", { ids: [] }); });
  await until(() => list.element.querySelector("[data-schedule-id]")?.textContent?.includes(t.schedule.missed), "a missed schedule to say so");
  await click(list.element.querySelector("[data-schedule-id] [role='switch'], [data-schedule-id] input[type='checkbox']"));
  await until(() => list.element.querySelector("[data-schedule-editor='true'] input[type='datetime-local']"), "the editor instead of a switch that jumps back");
  await click([...list.element.querySelectorAll("[data-schedule-editor='true'] button")].find((button) => button.textContent === t.schedule.cancel));
  const removeScheduleButton = [...list.element.querySelectorAll<HTMLButtonElement>("[data-schedule-id] .settings-link-button")].find((button) => button.textContent?.includes(t.schedule.remove));
  await click(removeScheduleButton);
  const confirmRemoveButton = [...list.element.querySelectorAll<HTMLButtonElement>("[data-schedule-id] .settings-inline-confirm .settings-link-button")].find((button) => button.textContent === t.schedule.removeConfirm);
  await click(confirmRemoveButton);
  await until(() => !list.element.querySelector("[data-schedule-id]"), "schedule removal");

  const narrow = stage("list-narrow", true);
  await narrow.render();
  await until(() => narrow.element.querySelector("[data-action-id='local/ghsearch']"), "the narrow list");
  check(overflowing(narrow.element).length === 0, "Narrow window: no button, tag or template overflows");

  const sample = stage("sample");
  await sample.render();
  await until(() => sample.element.querySelector("[data-sample='timestamp']"), "the official samples");
  check(sample.element.querySelectorAll("[data-sample]").length === 10, "New: the ten official samples are offered under the templates");
  await click(sample.element.querySelector("[data-sample='timestamp']"));
  await until(() => sample.element.querySelector("[data-actions-view='editor']"), "the sample in the editor");
  check(sample.element.querySelectorAll("[data-step]").length === 6 && !sample.element.querySelector("[data-summary='invalid']"), "Picking a sample opens a copy with all its steps that passes the check");

  const create = stage("create");
  await create.render();
  await until(() => create.element.querySelector("[data-template='search']"), "templates");
  await click(create.element.querySelector("[data-template='search']"));
  await until(() => create.element.querySelector("[data-actions-view='editor']"), "the editor");
  const step = () => create.element.querySelector("[data-step='1']")!;
  await choose(step(), t.fields.site, "GitHub");
  const url = step().querySelector<HTMLInputElement>("input.settings-input--mono")!;
  check(url.value === "https://github.com/search?q={{input|url}}", "Editor: picking GitHub from the common sites fills the address, no JSON needed");
  const title = create.element.querySelector<HTMLInputElement>(".actions-basics input")!;
  const named = locale === "en" ? "Search GitHub" : "用 GitHub 搜";
  await setValue(title, named);
  check(create.element.querySelector("[data-summary]")?.textContent?.includes("github.com"), "What it does updates as you edit and names github.com");
  const save = create.element.querySelector<HTMLButtonElement>("[data-action='save']")!;
  saveGate = new Promise((done) => { openSaveGate = done; });
  await click(save);
  await setValue(title, `${named} 2`);
  openSaveGate();
  await until(() => saves.length === 1 && !save.textContent?.includes(t.saving), "save");
  check(title.value === `${named} 2` && !save.disabled, "Typing while it saves is kept and can be saved next");
  await setValue(title, named);
  check((saves[0].steps as { url: string }[])[0].url.startsWith("https://github.com/") && String(saves[0].id).startsWith("local/"), "Save sends a valid local action with the GitHub address");

  await setValue(url, "ftp://github.com/{{input}}");
  check(step().classList.contains("actions-step--invalid") && step().querySelector(".actions-step__problems"), "Validation: a bad address marks its own card");
  check(create.element.querySelector("[data-summary='invalid']") && create.element.querySelector<HTMLButtonElement>("[data-action='save']")!.disabled, "and the summary says what to fix, with Save locked");
  await setValue(url, "https://github.com/search?q={{input|url}}");
  check(!step().classList.contains("actions-step--invalid"), "Fixing it clears the mark");

  await setValue(create.element.querySelector(".actions-add-step__select"), "show");
  await until(() => create.element.querySelector("[data-step='2']"), "a second step");
  const show = create.element.querySelector("[data-step='2']")!;
  const area = show.querySelector<HTMLTextAreaElement>("textarea")!;
  await setValue(area, "");
  const varSelect = show.querySelector<HTMLSelectElement>(".actions-variable__select")!;
  const inputOption = [...varSelect.options].findIndex((option) => option.textContent === t.variables.input);
  await setValue(varSelect, String(inputOption - 1));
  check(show.querySelector<HTMLTextAreaElement>("textarea")!.value === "{{input}}", "Variables: the menu inserts {{input}} into the field");
  const card = create.element.querySelector<HTMLElement>("[data-step='2']")!;
  await act(async () => {
    card.querySelector(".actions-step__grip")!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  });
  const transfer = new DataTransfer();
  await act(async () => {
    create.element.querySelector("[data-step='2']")!.dispatchEvent(new DragEvent("dragstart", { bubbles: true, dataTransfer: transfer }));
  });
  await act(async () => {
    const target = create.element.querySelector("[data-step='1']")!;
    target.dispatchEvent(new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: transfer }));
    target.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: transfer }));
  });
  check(create.element.querySelector("[data-step='1']")?.getAttribute("data-step-type") === "show", "Drag: dropping step 2 on step 1 reorders the cards");
  await click(create.element.querySelector("[data-step='2'] [aria-label='" + t.moveUp + "']"));
  check(create.element.querySelector("[data-step='1']")?.getAttribute("data-step-type") === "openUrl", "Move up does the same from the keyboard");

  await click(create.element.querySelector("[data-mode='json']"));
  const json = create.element.querySelector<HTMLTextAreaElement>(".actions-json__text")!;
  check(JSON.parse(json.value).steps.length === 2, "Advanced: JSON mode shows the same action");
  await setValue(json, "{ not json");
  check(create.element.querySelector(".actions-json [role='alert']"), "Broken JSON says so");
  await click(create.element.querySelector("[data-mode='form']"));
  check(create.element.querySelector(".actions-json"), "and keeps you in JSON until it parses");
  await setValue(json, JSON.stringify({ ...JSON.parse(JSON.stringify(saves[0])), steps: [{ type: "openUrl", url: "https://github.com/search?q={{input|url}}" }] }));
  await click(create.element.querySelector("[data-mode='form']"));
  check(create.element.querySelectorAll("[data-step]").length === 1, "Valid JSON goes back to the form with its changes");

  const trial = stage("trial");
  await trial.render();
  await until(() => trial.element.querySelector("[data-action-id='local/aisumm01'] [data-action='run']"), "the run button");
  await click(trial.element.querySelector("[data-action-id='local/aisumm01'] [data-action='run']"));
  await until(() => trial.element.querySelector("[data-trial]"), "the trial section");
  await setValue(trial.element.querySelector(".actions-trial textarea"), "很长的一段文字，需要总结成一句话。");
  await click(trial.element.querySelector("[data-action='trial']"));
  await until(() => trial.element.querySelector("[data-ask='confirm']"), "the confirmation");
  check(trial.element.querySelector("[data-ask='confirm']")?.textContent?.includes(locale === "en" ? "Gives your text to AI" : "会把你的文字交给 AI"), "Trial: an action that needs a yes asks in the page first");
  await click(trial.element.querySelector("[data-action='confirm']"));
  await until(() => trial.element.querySelector("[data-trial='done']"), "the finished trial");
  const lastRun = runs[runs.length - 1];
  check(lastRun?.confirmed === true && lastRun?.content === "shown-1" && lastRun?.trace === true && lastRun?.surface === "settings" && lastRun?.input === "很长的一段文字，需要总结成一句话。", "It runs again with the yes, the same input and trace on");
  check(trial.element.querySelectorAll("[data-status='ok']").length === 2 && trial.element.querySelector(".actions-trial__step pre")?.textContent === "一句话", "Each step shows its state and output");
  check(trial.element.querySelector(".actions-trial__shown") && trial.element.textContent?.includes(t.trialAiCloud), "What the island would show and where AI ran are listed");

  asksForNumber = true;
  await click(trial.element.querySelector("[data-action='trial']"));
  await until(() => trial.element.querySelector("[data-ask='params'] input"), "the number to fill in");
  const number = () => trial.element.querySelector<HTMLInputElement>("[data-ask='params'] input")!;
  check(number().value === "2", "Trial: a number starts from its default");
  for (const typed of ["-", "-1", "-1.", "-1.5"]) {
    await setValue(number(), typed);
    check(number().value === typed, `Trial: a number field keeps "${typed}" while typing`);
  }
  await setValue(number(), "-1.5x");
  const runsBefore = runs.length;
  await click(trial.element.querySelector("[data-ask='params'] [type='submit']"));
  check(runs.length === runsBefore && number().getAttribute("aria-invalid") === "true", "Trial: something that is not a number is marked and not sent");
  await setValue(number(), "-1.5");
  await click(trial.element.querySelector("[data-ask='params'] [type='submit']"));
  await until(() => runs.length === runsBefore + 1, "the run with the number");
  check(runs[runs.length - 1].params?.ratio === -1.5, "Trial: the number goes out as a number");
  asksForNumber = false;

  const prompting = stage("prompting");
  await prompting.render();
  await until(() => prompting.element.querySelector("[data-action-id='local/aisumm01'] [data-action='edit']"), "the AI action");
  await click(prompting.element.querySelector("[data-action-id='local/aisumm01'] [data-action='edit']"));
  await until(() => prompting.element.querySelector("[data-step='1']"), "its steps");
  await choose(prompting.element.querySelector("[data-step='1']")!, t.fields.aiMode, "custom");
  const prompt = () => [...prompting.element.querySelectorAll<HTMLElement>("[data-step='1'] .actions-field")].find((field) => field.querySelector(".actions-field__label")?.textContent === t.fields.aiPrompt)?.querySelector("textarea");
  await setValue(prompt(), "");
  check(prompt()?.value === "", "Steps: clearing the custom prompt leaves its field open to type in");
  prompting.element.remove();

  const market = stage("market");
  await market.render();
  await until(() => market.element.querySelector("[data-action-id='@someone/shout'] [data-action='edit']"), "the market row");
  await click(market.element.querySelector("[data-action-id='@someone/shout'] [data-action='edit']"));
  await until(() => market.element.querySelector("[data-read-only='true']"), "the read-only editor");
  check(market.element.querySelector<HTMLInputElement>(".actions-basics input")?.readOnly && !market.element.querySelector(".actions-step__grip"), "Market: the editor is read-only");
  await click(market.element.querySelector("[data-action='copy']"));
  await until(() => market.element.querySelector("[data-read-only='false']"), "the copy");
  check(market.element.querySelector<HTMLInputElement>(".actions-basics input")?.value.includes(t.copySuffix.trim()), "Copy to edit opens a local copy");

  check(overflowing(gallery).length === 0, "Nothing overflows its stage");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  messages.push(`FAIL ${error instanceof Error ? error.message : String(error)}`);
  document.documentElement.dataset.testResult = "failed";
}
document.getElementById("results")!.textContent = messages.join("\n");
