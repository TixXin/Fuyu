import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { actionsV1, commandsV1, type ActionEntry, type ActionImportSource, type ActionSummaryInfo } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { I18nProvider, LOCALE_STORAGE_KEY, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { checkAction } from "../../../packages/plugin-market/src/actions/index.mjs";
import { ACTION_IMPORT_EVENT, type ActionRequest } from "../../../src/desktop/ui/features/actions/api.ts";
import { SHARE_LINK_PREFIX } from "../../../src/desktop/ui/features/actions/share.ts";

const locale = document.documentElement.lang === "en" ? "en" : "zh-CN";
const savedLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
localStorage.setItem(LOCALE_STORAGE_KEY, locale);
window.addEventListener("beforeunload", () => {
  if (savedLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
  else localStorage.setItem(LOCALE_STORAGE_KEY, savedLocale);
});
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true, isTauri: true });

let pending: ActionRequest | null = null;
const invoked: { command: string; args: Record<string, unknown> }[] = [];
mockIPC(
  (command, args) => {
    invoked.push({ command, args: (args ?? {}) as Record<string, unknown> });
    if (command === "get_platform_support") return { os: "windows", unsupported: [], devBuild: false };
    if (command === "take_pending_action_import") {
      const next = pending;
      pending = null;
      return next;
    }
    if (command === "save_action_file") return `C:\\Users\\me\\Downloads\\${String((args as { fileName: string }).fileName)}`;
    return null;
  },
  { shouldMockEvents: true },
);
const copied: string[] = [];
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => void copied.push(text) } });

const { windowServices } = await import("../../../src/desktop/ui/features/plugin-kernel/services");
const { ActionsPage } = await import("../../../src/desktop/ui/features/actions/settings/ActionsPage");
const t = TRANSLATIONS[locale].settings.actions;

type Doc = Record<string, unknown> & { id: string };
const docs = new Map<string, Doc>();
const imported = new Map<string, ActionImportSource>();
const saves: { doc: Doc; from?: ActionImportSource | "market" }[] = [];
const entryOf = (doc: Doc): ActionEntry => {
  const check = checkAction(doc);
  if (!check.ok) throw Object.assign(new Error("the action is not valid"), { code: "invalid", data: { errors: check.errors } });
  return { id: doc.id, doc, summary: check.summary as unknown as ActionSummaryInfo, available: true, enabled: true, imported: imported.get(doc.id) ?? null, revoked: null, missingSecrets: [], command: null };
};
const SEARCH: Doc = { format: 1, id: "local/ghsearch", title: { "zh-CN": "用 GitHub 搜", en: "Search GitHub" }, accepts: { input: "text" }, steps: [{ type: "openUrl", url: "https://github.com/search?q={{input|url}}" }] };
const lookup = (id: string, title: string): Doc => ({
  format: 1,
  id,
  title,
  accepts: { input: "text" },
  steps: [{ type: "http", method: "GET", url: "https://api.example.com/q?s={{input|url}}" }, { type: "show", text: "{{prev}}" }],
});
docs.set(SEARCH.id, SEARCH);
docs.set("local/friend01", lookup("local/friend01", "Old lookup"));

windowServices.provide(commandsV1, { list: () => ({ items: [] }), run: () => null, setKeybinding: () => ({ items: [] }), view: () => { throw new Error("no command views here"); }, action: () => { throw new Error("no command views here"); }, closeView: () => ({ closed: false }) });
const provider = windowServices.provide(actionsV1, {
  list: () => ({ actions: [...docs.values()].map(entryOf), broken: [] }),
  get: ({ id }) => entryOf(docs.get(id)!),
  save: ({ doc, from }) => {
    const entry = entryOf(doc as Doc);
    saves.push({ doc: doc as Doc, from });
    if (from && from !== "market") imported.set(entry.id, from);
    docs.set(entry.id, doc as Doc);
    queueMicrotask(() => provider.emit("changed", { ids: [entry.id] }));
    return entryOf(doc as Doc);
  },
  remove: ({ id }) => ({ removed: docs.delete(id) }),
  setRevoked: ({ id }) => entryOf(docs.get(id)!),
  setEnabled: ({ id }) => entryOf(docs.get(id)!),
  run: (params) => ({ runId: "r", actionId: params.id, state: "done" as const, output: null, shown: [], ai: null, error: null }),
  cancel: () => ({ canceled: false }),
  secrets: () => ({ names: [], missing: [] }),
  setSecret: () => ({ names: [], missing: [] }),
  removeSecret: () => ({ names: [], missing: [] }),
  listSchedules: () => ({ schedules: [] }),
  saveSchedule: ({ schedule }) => ({ id: schedule.id ?? "sch_mock", actionId: schedule.actionId, enabled: schedule.enabled ?? true, trigger: schedule.trigger, catchUpMissed: schedule.catchUpMissed ?? false, notifyOnFailure: schedule.notifyOnFailure ?? true, createdAt: 0, updatedAt: 0, lastRun: null, nextRuns: [], actionAvailable: true }),
  removeSchedule: () => ({ removed: false }),
  runSchedule: ({ id }) => ({ runId: "r", actionId: id, state: "done" as const, output: null, shown: [], ai: null, error: null }),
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
    remove: () =>
      act(async () => {
        root.unmount();
        element.remove();
      }),
  };
};
const overflowing = (scope: Element) =>
  [...scope.querySelectorAll<HTMLElement>(".actions-btn, .actions-tag, .actions-import__title, .actions-import__source")].filter((element) => element.scrollWidth > element.clientWidth + 1 || element.getBoundingClientRect().right > scope.getBoundingClientRect().right + 1);
const dialog = (scope: Element) => scope.querySelector<HTMLElement>("[role='dialog']");

try {
  const install = stage("install");
  await install.render();
  await until(() => install.element.querySelector("[data-action-id='local/ghsearch']"), "the list");
  check(!dialog(install.element), "Nothing waiting: the page opens without a dialog");
  pending = { kind: "install", id: "@someone/shout" };
  await act(async () => { await emit(ACTION_IMPORT_EVENT); });
  await until(() => dialog(install.element), "the install dialog");
  check(dialog(install.element)?.dataset.actionMarketDetail === "@someone/shout" && dialog(install.element)?.textContent?.includes("@someone/shout"), "fuyu://action/install: the event pulls the request and opens the market detail for that id");
  await until(() => dialog(install.element)?.dataset.phase === "failed", "the market detail to give up without a market");
  check(!install.element.querySelector("[data-action='import']") && !install.element.querySelector("[data-action='install']"), "and offers nothing to install when the market cannot read it");

  const link = stage("link");
  pending = { kind: "link", text: JSON.stringify(lookup("local/friend01", "Friend's lookup")) };
  await link.render();
  await until(() => dialog(link.element), "the link dialog");
  const linkDialog = dialog(link.element)!;
  check(linkDialog.dataset.import === "ready" && linkDialog.dataset.from === "link" && linkDialog.textContent?.includes(t.share.fromLink), "Share link: the dialog says where it came from");
  check(linkDialog.querySelector("[data-warning='unreviewed']")?.textContent === t.share.warning, "It warns that the action was not reviewed by the market");
  check(linkDialog.querySelector("[data-summary]")?.textContent?.includes("api.example.com") && linkDialog.querySelector("[data-summary]")?.getAttribute("data-summary") === "medium", "What it does comes from the validator and names the site and risk");
  check(linkDialog.querySelector("[data-replaces='local/friend01']")?.textContent?.includes("Old lookup"), "Importing over an action you have says which one it replaces");
  check(document.activeElement === linkDialog.querySelector("[data-action='cancel']"), "Cancel has the focus, so Enter does not import by accident");

  const accept = stage("accept");
  pending = { kind: "file", fileName: "friend.fuyuaction", text: JSON.stringify(lookup("local/friend02", "Friend's other lookup")) };
  await accept.render();
  await until(() => accept.element.querySelector("[data-action='import']"), "the import button");
  check(dialog(accept.element)?.textContent?.includes("friend.fuyuaction"), "File: the dialog names the file");
  await click(accept.element.querySelector("[data-action='import']"));
  await until(() => !dialog(accept.element) && accept.element.querySelector("[data-action-id='local/friend02'] [data-unreviewed]"), "the imported row");
  check(saves[saves.length - 1]?.doc.id === "local/friend02" && saves[saves.length - 1]?.from === "file", "Import saves the action with where it came from");
  check(accept.element.querySelector("[data-imported='local/friend02']"), "The page says it was imported");
  check(accept.element.querySelector("[data-action-id='local/friend02'] [data-unreviewed]")?.textContent === t.share.unreviewed && !accept.element.querySelector("[data-action-id='local/ghsearch'] [data-unreviewed]"), "The list marks only the imported action as not reviewed");

  const drop = stage("drop");
  await drop.render();
  await until(() => drop.element.querySelector("[data-action='import-file']"), "the import button");
  const transfer = new DataTransfer();
  transfer.items.add(new File(['{"format":1,"id":"local/badbad01","steps":[]}'], "broken.fuyu-action.json", { type: "application/json" }));
  await act(async () => {
    const zone = drop.element.querySelector(".actions-dropzone")!;
    zone.dispatchEvent(new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: transfer }));
  });
  check(drop.element.querySelector(".actions-dropzone")?.getAttribute("data-dragging") === "true", "Dragging a file over the page shows where to drop it");
  await act(async () => {
    drop.element.querySelector(".actions-dropzone")!.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: transfer }));
  });
  await until(() => dialog(drop.element), "the dropped file's dialog");
  check(dialog(drop.element)?.dataset.import === "invalid" && drop.element.querySelector("[data-summary='invalid'] li"), "A dropped file that fails the check says why");
  check(!drop.element.querySelector("[data-action='import']") && drop.element.querySelector(".actions-dropzone")?.getAttribute("data-dragging") === "false", "and cannot be imported");

  const narrow = stage("narrow", true);
  pending = { kind: "file", fileName: "a-file-with-a-rather-long-name-for-a-narrow-window.fuyuaction", text: JSON.stringify(lookup("local/friend03", "A lookup with a long title that has to wrap")) };
  await narrow.render();
  await until(() => dialog(narrow.element), "the narrow dialog");
  check(overflowing(narrow.element).length === 0, "Narrow window: the dialog's title, source and buttons stay inside");

  const share = stage("share");
  await share.render();
  await until(() => share.element.querySelector("[data-action-id='local/ghsearch'] [data-action='export']"), "the export button");
  await click(share.element.querySelector("[data-action-id='local/ghsearch'] [data-action='export']"));
  await until(() => invoked.some((call) => call.command === "save_action_file"), "the export");
  const saved = invoked.find((call) => call.command === "save_action_file")!.args;
  check(String(saved.fileName).endsWith(".fuyuaction") && JSON.parse(String(saved.content)).id === "local/ghsearch", "Export file writes the action as .fuyuaction");
  await click(share.element.querySelector("[data-action-id='local/ghsearch'] [data-action='link']"));
  await until(() => copied.length === 1, "the copied link");
  check(copied[0].startsWith(SHARE_LINK_PREFIX), "Copy link puts a fuyu://action/import link on the clipboard");
  await share.remove();

  check(overflowing(gallery).length === 0, "Nothing overflows its stage");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  messages.push(`FAIL ${error instanceof Error ? error.message : String(error)}`);
  document.documentElement.dataset.testResult = "failed";
}
document.getElementById("results")!.textContent = messages.join("\n");
