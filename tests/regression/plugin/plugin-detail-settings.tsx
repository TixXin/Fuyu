import { act, StrictMode, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { commandsV1, pluginConfigV1, type CommandItem } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import "../../../src/desktop/ui/windows/settings/PluginPage.css";
import { I18nProvider, LOCALE_STORAGE_KEY, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { AccessReader } from "../../../src/desktop/ui/windows/settings/PluginAccessRecord";
import { normalizeAccess } from "../../../src/desktop/ui/windows/settings/pluginAccess";
import type { InstalledEntry } from "../../../src/desktop/ui/windows/settings/pluginEntries";
import type { PluginDetailTab } from "../../../src/desktop/ui/windows/settings/pluginPageHandoff";
import type { DiagnosisLinks } from "../../../src/desktop/ui/windows/settings/PluginDiagnosisTab";
import type { PluginDiagnosis } from "../../../src/desktop/ui/windows/settings/pluginDiagnosis";
import type { PluginStatus } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";
import { approvalGrants, approvalRevoke, setApprovalGrant } from "./approvalGrantMocks";

const locale = "zh-CN";
const savedLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
localStorage.setItem(LOCALE_STORAGE_KEY, locale);
window.addEventListener("beforeunload", () => {
  if (savedLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
  else localStorage.setItem(LOCALE_STORAGE_KEY, savedLocale);
});
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true, isTauri: true });
const invoked: { command: string; payload: unknown }[] = [];
const systemGrants = new Map<string, { pluginId: string; scopes: string[]; updatedAt: number }>();
mockIPC((command, payload) => {
  invoked.push({ command, payload });
  if (command === "get_platform_support") return { os: "windows", unsupported: [], devBuild: false };
  if (command === "get_plugin_approval_grants") return [...approvalGrants.values()];
  if (command === "set_plugin_approval_grant") return setApprovalGrant(payload);
  if (command === "get_plugin_system_grants") return [...systemGrants.values()];
  if (command === "get_plugin_system_audit") return [];
  if (command === "set_plugin_system_grant") {
    const { pluginId, scope, granted } = payload as { pluginId: string; scope: string; granted: boolean };
    const prev = new Set(systemGrants.get(pluginId)?.scopes ?? []);
    if (granted) prev.add(scope);
    else prev.delete(scope);
    if (prev.size === 0) {
      systemGrants.delete(pluginId);
      return null;
    }
    const next = { pluginId, scopes: [...prev], updatedAt: 1000 };
    systemGrants.set(pluginId, next);
    return next;
  }
  if (command === "revoke_plugin_system_grants") {
    const { pluginId } = payload as { pluginId: string };
    return systemGrants.delete(pluginId);
  }
  return null;
});

const { windowServices } = await import("../../../src/desktop/ui/features/plugin-kernel/services");
const { windowSlots } = await import("../../../src/desktop/ui/features/plugin-kernel/slots");
const { PluginDetailModal } = await import("../../../src/desktop/ui/windows/settings/PluginDetailModal");

const t = TRANSLATIONS[locale].settings.pluginHost.page.detail;
const ta = t.access;
const readAccess: AccessReader = (plugin) =>
  Promise.resolve(
    normalizeAccess(plugin, {
      version: "1.2.0",
      since: Date.UTC(2026, 11, 1),
      previousVersion: "1.1.0",
      recording: { services: true, network: true, files: true, programs: false },
      kinds: {
        services: [{ name: "timers/v1", detail: ["start"], count: 3, first: 1, last: 2, fresh: false }],
        network: [{ name: "evil.example.net", count: 1, first: 3, last: 3, detail: [], fresh: true, undeclared: true }, { name: "api.example.com", count: 9, first: 1, last: 2, detail: [], fresh: false, undeclared: false }],
        files: [{ name: "~/Documents/notes.txt", count: 1, first: 2, last: 2, detail: ["read"], fresh: true }],
        programs: [],
      },
      dropped: { network: 2 },
    }),
  );
const emptyAccess: AccessReader = (plugin) => Promise.resolve(normalizeAccess(plugin, { version: "1.0.0", since: 1, previousVersion: null, recording: { services: true, network: true, files: true, programs: true }, kinds: {}, dropped: {} }));
const failingAccess: AccessReader = () => Promise.reject(new Error("host gone"));
const loc = (zh: string, en: string) => ({ "zh-CN": zh, en });
const CLOCK = "@someone/clock";

windowServices.provide(pluginConfigV1, {
  list: () => ({ items: [] }),
  get: ({ id }) => ({ id, schema: null, values: {}, defaults: {} }),
  set: ({ id }) => ({ id, schema: null, values: {}, defaults: {} }),
  reset: ({ id }) => ({ id, schema: null, values: {}, defaults: {} }),
  setSecret: ({ id }) => ({ id, schema: null, values: {}, defaults: {} }),
  readRaw: ({ id }) => ({ id, raw: {}, ignoredKeys: [] }),
});

const command = (pluginId: string, id: string, zh: string, en: string, active = true, keybinding: string | null = null): CommandItem => ({
  pluginId, pluginName: null, id, title: loc(zh, en), defaultKeybinding: keybinding, keybinding, active, conflicts: [],
});
const commands: CommandItem[] = [
  command(CLOCK, "add-city", "添加城市", "Add a city", true, "Alt+Shift+C"),
  command(CLOCK, "broken", "坏掉的命令", "Broken command"),
  command(CLOCK, "unhandled", "没接上的命令", "Unhandled command"),
  command("@me/gadget", "poke", "戳一下", "Poke", false),
  command("@someone/todo-sync", "sync", "立即同步", "Sync now"),
];
const runs: string[] = [];
let finishRun: (() => void) | null = null;
windowServices.provide(commandsV1, {
  list: () => ({ items: commands }),
  run: ({ plugin, command: id }) => {
    runs.push(`${plugin}:${id}`);
    if (id === "broken") return Promise.reject(new Error("the clock service is not responding"));
    if (id === "unhandled") return Promise.reject(Object.assign(new Error(`command ${id} of plugin ${plugin} is not running`), { code: "not-running" }));
    return new Promise<null>((resolve) => {
      finishRun = () => resolve(null);
    });
  },
  setKeybinding: () => ({ items: commands }),
  view: () => {
    throw new Error("no command views here");
  },
  action: () => {
    throw new Error("no command views here");
  },
  closeView: () => ({ closed: false }),
});

function ClockSection() {
  const [inBar, setInBar] = useState(false);
  return (
    <section className="demo-clock" data-demo-section="clock">
      <h3>世界时钟</h3>
      <label>
        <input type="checkbox" checked={inBar} onChange={(event) => setInBar(event.currentTarget.checked)} />
        <span>{inBar ? "收起条上显示：开" : "收起条上显示：关"}</span>
      </label>
    </section>
  );
}
const ClockExtra = () => <p data-demo-section="clock-extra">时区列表</p>;
const OtherSection = () => <p data-demo-section="other">别的插件的设置</p>;
const BuiltinSection = () => <p data-demo-section="builtin">内置功能的设置</p>;
const registry = windowSlots("settings");
registry.add("settings.section/v1", { id: "world-clock", category: "pluginsV3", component: ClockSection }, CLOCK, { external: true });
registry.add("settings.section/v1", { id: "world-clock.zones", category: "todos", component: ClockExtra }, CLOCK, { external: true });
registry.add("settings.section/v1", { id: "notes", category: "pluginsV3", component: OtherSection }, "@someone/notes", { external: true });
registry.add("settings.section/v1", { id: "world-clock.builtin", category: "pluginsV3", component: BuiltinSection }, CLOCK, { external: false });

const plugin = (id: string, state: string): PluginStatus => ({ id, name: id, state, kind: "third-party", source: "market" });
const entry = (id: string, title: string, state: string): InstalledEntry => ({
  id, title, icons: [], plugin: plugin(id, state), description: null, version: "1.0.0", publisher: "someone", source: "market", managed: true, removable: true,
  enabled: state !== "disabled", status: { dot: state === "running" ? "ok" : state === "disabled" ? "off" : "wait", label: state === "running" ? null : state === "disabled" ? "off" : "waiting", note: null, attention: false },
  reach: null, marketVersion: null, settings: null, places: [],
});
const clock = entry(CLOCK, "世界时钟", "running");
const weather = entry("@fuyu/weather", "天气", "running");
const gadget = entry("@me/gadget", "小工具", "disabled");
const todoSync = entry("@someone/todo-sync", "待办同步", "waiting");
const byHand: InstalledEntry = { ...entry("@ann/hand", "手装插件", "running"), source: "manual", plugin: { ...plugin("@ann/hand", "running"), source: "manual", tier: "restricted", heldClients: ["island", "settings"] }, status: { dot: "ok", label: null, note: { kind: "interfaceHeld" }, attention: false } };
const trustedByHand: InstalledEntry = { ...byHand, plugin: { ...byHand.plugin, tier: undefined } };

const fromTeam: InstalledEntry = { ...entry("@acme/team", "团队插件", "running"), plugin: { ...plugin("@acme/team", "running"), tier: "restricted" }, unreviewed: true };

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 60) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const until = async (ready: () => boolean, label: string) => {
  for (let i = 0; i < 60; i += 1) {
    if (ready()) return;
    await settle(50);
  }
  throw new Error(`timed out waiting for ${label}`);
};
const click = (element: Element | null | undefined) => act(async () => { if (!element) throw new Error("missing element to click"); (element as HTMLElement).click(); });
const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
let root: Root | null = null;

async function show(item: InstalledEntry, tab: PluginDetailTab, stale = false, access?: AccessReader, diagnosis?: DiagnosisLinks) {
  if (root) await act(async () => root!.unmount());
  const host = document.createElement("div");
  stage.replaceChildren(host);
  root = createRoot(host);
  await act(async () => {
    root!.render(
      <StrictMode>
        <I18nProvider>
          <PluginDetailModal entry={item} initialTab={tab} stale={stale} readAccess={access} diagnosis={diagnosis} onClose={() => undefined} onAction={() => undefined} onOpenShortcuts={() => undefined} />
        </I18nProvider>
      </StrictMode>,
    );
  });
  await settle(80);
  return document.querySelector<HTMLElement>(`[data-plugin-detail='${item.id}']`)!;
}
const visible = (element: Element | null) => element instanceof HTMLElement && getComputedStyle(element).display !== "none";
const runButton = (dialog: HTMLElement, id: string) => dialog.querySelector<HTMLButtonElement>(`[data-command='${id}'] [data-action='run-command']`)!;

try {
  let dialog = await show(clock, "settings");
  const sections = dialog.querySelector("[data-plugin-sections='@someone/clock']");
  check(sections?.querySelector("[data-demo-section='clock']"), "Settings: a plugin's own settings section shows in its detail dialog");
  check(sections?.querySelector("[data-demo-section='clock-extra']"), "A section the plugin files under another category still shows, because sections belong to the plugin by id");
  check(!dialog.querySelector("[data-demo-section='other']") && !dialog.querySelector("[data-demo-section='builtin']"), "Sections from other plugins and built-in sections stay out");
  check(!visible(dialog.querySelector(".plugin-detail__no-settings")), "The 'no settings' note hides when the plugin has its own section");
  await click(sections?.querySelector("input[type='checkbox']"));
  check(sections?.textContent?.includes("收起条上显示：开"), "The section works in place: toggling its control changes it");

  dialog = await show(weather, "settings");
  check(!dialog.querySelector("[data-plugin-sections]") && visible(dialog.querySelector(".plugin-detail__no-settings")), "A plugin with no section and no form says it has no settings");

  dialog = await show(gadget, "settings");
  check(dialog.querySelector("[data-settings-off]")?.textContent === t.settingsOff, "A plugin that is not running says its own settings show once it runs");

  dialog = await show(clock, "commands");
  check(!dialog.querySelector("[data-run-blocked]") && dialog.querySelectorAll("[data-action='run-command']").length === 3, "Commands: each command of a running plugin has a Run button");
  const add = runButton(dialog, "add-city");
  await click(add);
  check(runs.includes("@someone/clock:add-city"), "Run calls commands.run with the plugin and command id");
  check(add.disabled && add.getAttribute("aria-busy") === "true" && add.textContent === t.running, "While it runs the button is busy and says so");
  await act(async () => finishRun?.());
  await until(() => add.textContent === t.ran, "the done label");
  check(!add.disabled, "When it finishes the button says it ran");
  await until(() => add.textContent === t.run, "the button to settle back");
  check(add.closest("[data-run-state]")?.getAttribute("data-run-state") === "idle", "and goes back to Run after a moment");
  await click(runButton(dialog, "broken"));
  await until(() => Boolean(dialog.querySelector("[data-command='broken'] [data-run-error]")), "the failure message");
  check(dialog.querySelector("[data-command='broken'] [data-run-error]")?.textContent === t.runFailed("the clock service is not responding") && !runButton(dialog, "broken").disabled, "A failed run shows why and the button can be pressed again");

  await click(runButton(dialog, "unhandled"));
  await until(() => Boolean(dialog.querySelector("[data-command='unhandled'] [data-run-error]")), "the unhandled message");
  check(dialog.querySelector("[data-command='unhandled'] [data-run-error]")?.textContent === t.runFailed(t.runNotHandled), "A command the plugin declared but never handles says the plugin needs an update instead of the raw host message");

  dialog = await show(clock, "commands", true);
  check(dialog.querySelector("[data-run-blocked='offline']")?.textContent === t.runBlocked.offline && runButton(dialog, "add-city").disabled && runButton(dialog, "add-city").title === t.runBlocked.offline, "Run is locked with a reason when the plugin process is not connected");
  dialog = await show(gadget, "commands");
  check(dialog.querySelector("[data-run-blocked='off']") && runButton(dialog, "poke").disabled, "Run is locked with a reason when the plugin is off");
  dialog = await show(todoSync, "commands");
  check(dialog.querySelector("[data-run-blocked='notRunning']") && runButton(dialog, "sync").disabled, "Run is locked with a reason when the plugin is not running yet");

  const before = runs.length;
  await click(runButton(dialog, "sync"));
  check(runs.length === before, "A locked Run button does not call commands.run");

  dialog = await show(clock, "activity", false, readAccess);
  const record = dialog.querySelector("[data-access-record]");
  const network = record?.querySelector("[data-access-kind='network']");
  check(record?.querySelector(".plugin-page__heading-meta")?.textContent?.startsWith("1.2.0"), "Activity: the access record names the version it covers");
  check(network?.querySelector("[data-access-entry='evil.example.net'] [data-access-undeclared]") && network.querySelector("[data-access-entry='evil.example.net'] [data-access-fresh]"), "An address the plugin did not declare, new in this version, carries both marks");
  check(!network?.querySelector("[data-access-entry='api.example.com'] [data-access-fresh]") && !network?.querySelector("[data-access-entry='api.example.com'] [data-access-undeclared]"), "A declared address it already used last version carries neither");
  check(network?.textContent?.includes(ta.dropped(2)), "It says how many more addresses were not recorded");
  check(record?.querySelector("[data-access-kind='services']")?.textContent?.includes("start"), "Services list the methods it called");
  check(record?.querySelector("[data-access-entry='~/Documents/notes.txt']")?.textContent?.includes(ta.modes.read), "Files say whether they were read or written");
  check(record?.querySelector("[data-access-kind='programs'] [data-access-not-recorded]")?.textContent === ta.notRecorded, "A kind this Node cannot record says so instead of looking empty");
  check(record?.querySelector(".plugin-foot")?.textContent?.includes(ta.freshSince("1.1.0")), "The note says what New is measured against");
  dialog = await show(clock, "activity", false, emptyAccess);
  check(dialog.querySelector("[data-access-empty]")?.textContent === ta.empty, "A version with nothing seen yet says so");
  dialog = await show(clock, "activity", false, failingAccess);
  check(dialog.querySelector("[data-access-failed]")?.textContent === ta.failed, "A record that cannot be read says so");
  dialog = await show(clock, "activity", true, readAccess);
  check(dialog.querySelector("[data-access-offline]")?.textContent === ta.offline, "With the plugin process not connected the record says it is not available");

  dialog = await show(byHand, "overview");
  const trust = dialog.querySelector("[data-trust='restricted']");
  check(dialog.querySelector("[data-badge='restricted']")?.textContent === TRANSLATIONS[locale].settings.pluginHost.page.badges.restricted, "Trust: a plugin installed by hand that runs restricted says so in its heading");
  check(trust?.textContent?.includes(t.trust.restrictedNote), "Its overview explains what the restricted process cannot do");
  check(!dialog.querySelector("[data-note='interfaceHeld']"), "The overview does not repeat the held interface note next to the trust card");
  await click(trust?.querySelector("[data-action='trust']"));
  await until(() => invoked.some((call) => call.command === "set_plugin_trusted"), "the trust command");
  check(JSON.stringify(invoked.find((call) => call.command === "set_plugin_trusted")?.payload) === JSON.stringify({ id: "@ann/hand", trusted: true }), "Trust hands the question to the native dialog by plugin id");
  dialog = await show(byHand, "settings");
  check(dialog.querySelector(".plugin-detail__no-settings")?.textContent === TRANSLATIONS[locale].settings.pluginHost.page.notes.interfaceHeld, "Its settings tab says the interface loads once it is trusted instead of claiming there are no settings");
  dialog = await show(trustedByHand, "overview");
  check(dialog.querySelector("[data-trust='trusted']") && dialog.querySelector("[data-action='untrust']") && !dialog.querySelector("[data-badge='restricted']"), "A trusted plugin installed by hand offers to go back to restricted");
  dialog = await show(fromTeam, "overview");
  check(dialog.querySelector("[data-trust='restricted'] [data-action='trust']"), "A restricted plugin from a team source can be trusted from its details too");
  dialog = await show({ ...fromTeam, plugin: { ...fromTeam.plugin, tier: undefined } }, "overview");
  check(dialog.querySelector("[data-trust='trusted'] [data-action='untrust']"), "and once trusted it can be put back");
  dialog = await show(clock, "overview");
  check(!dialog.querySelector("[data-trust]"), "A reviewed market plugin has nothing to trust");
  dialog = await show(byHand, "activity", false, readAccess);
  check(dialog.querySelector("[data-access-blocked]")?.textContent === t.access.blocked, "A restricted plugin's access record says its files and programs were blocked");

  const td = t.diagnosis;
  const SYNC_SERVICE = "someone.todo-sync-calendar-bridge-with-a-long-name/v1";
  const diagnoses: Record<string, PluginDiagnosis> = {
    "@someone/todo-sync": {
      id: "@someone/todo-sync", state: "waiting",
      problems: [
        { code: "service-provider-failed", level: "error", service: "fuyu.weather/v1", provider: "@fuyu/weather", reason: "weather API key missing" },
        { code: "service-missing", level: "error", service: "bob.calendar/v1", scope: "bob" },
      ],
      uses: [{ service: "fuyu.weather/v1", required: true, provider: "@fuyu/weather", ready: false }, { service: "bob.calendar/v1", required: true, provider: null, ready: false }, { service: "clients", required: true, provider: "host", ready: true }],
      usedBy: [{ plugin: CLOCK, service: SYNC_SERVICE, required: false }],
    },
    [CLOCK]: { id: CLOCK, state: "running", problems: [], uses: [], usedBy: [] },
  };
  const opened: string[] = [];
  const links: DiagnosisLinks = {
    read: (id) => Promise.resolve(diagnoses[id] ?? null),
    plugins: [clock, weather, gadget, todoSync],
    market: { installed: [], plugins: [{ name: "@bob/calendar", displayName: loc("鲍勃日历", "Bob calendar"), install: { confirmation: { provides: ["bob.calendar/v1"] } }, manual: null, autoUpdate: null }] } as unknown as DiagnosisLinks["market"],
    onOpenPlugin: (id) => opened.push(`plugin:${id}`),
    onOpenMarket: (id) => opened.push(`market:${id}`),
  };
  dialog = await show(todoSync, "diagnosis", false, undefined, links);
  await until(() => Boolean(dialog.querySelector("[data-diagnosis]")), "the diagnosis");
  const failed = dialog.querySelector("[data-problem='service-provider-failed']");
  check(dialog.querySelector("[data-tab='diagnosis']")?.textContent === t.tabs.diagnosis, "Diagnosis: the detail dialog has a Diagnosis tab");
  check(failed?.textContent?.includes(td.codes["service-provider-failed"].message.replace("{service}", "fuyu.weather/v1").replace("{provider}", "@fuyu/weather").replace("{reason}", "weather API key missing")), "A plugin waiting on a failed provider names the service, the provider and why it did not start");
  check(failed?.textContent?.includes(td.fixLine(td.codes["service-provider-failed"].fix.replace("{provider}", "@fuyu/weather"))), "and says what to do");
  await click(failed?.querySelector("[data-open-plugin='@fuyu/weather']"));
  check(opened.includes("plugin:@fuyu/weather"), "The provider's name opens that plugin's diagnosis");
  const missing = dialog.querySelector("[data-problem='service-missing']");
  check(missing?.querySelector("[data-market-has]")?.textContent?.includes("鲍勃日历"), "A service no installed plugin provides points to the market plugin that does");
  await click(missing?.querySelector("[data-market-has] button"));
  check(opened.includes("market:@bob/calendar"), "and opens it in the market");
  const uses = dialog.querySelector("[data-diagnosis-uses]");
  check(uses?.querySelector("[data-use='bob.calendar/v1']")?.textContent?.includes(td.nobody) && uses.querySelector("[data-use='clients']")?.textContent?.includes(td.fromApp), "It depends on: each service with who provides it");
  check(dialog.querySelector("[data-diagnosis-used-by]")?.textContent?.includes(td.through(SYNC_SERVICE)), "Depends on it: the plugins that use it and through which service");
  stage.style.width = "340px";
  dialog.style.width = "316px";
  await settle();
  const panel = dialog.querySelector<HTMLElement>(".plugin-dialog__body")!;
  const tabList = dialog.querySelector<HTMLElement>(".plugin-tabs")!;
  const dialogRect = dialog.getBoundingClientRect();
  const tabsFit = [...tabList.querySelectorAll<HTMLElement>("[role='tab']")].every((item) => item.getBoundingClientRect().right <= dialogRect.right + 1);
  check(panel.scrollWidth <= panel.clientWidth + 1, "At a narrow width the diagnosis wraps instead of scrolling sideways");
  check(tabList.scrollWidth <= tabList.clientWidth + 1 && tabsFit, "At a narrow width the detail tabs wrap instead of clipping the Diagnosis tab");
  dialog.style.width = "";
  stage.style.width = "";
  dialog = await show(clock, "diagnosis", false, undefined, links);
  await until(() => Boolean(dialog.querySelector("[data-diagnosis-ok]")), "the all-clear");
  check(dialog.querySelector("[data-diagnosis-ok]")?.textContent === td.ok && dialog.textContent?.includes(td.usesNothing) && dialog.textContent.includes(td.usedByNobody), "A running plugin with nothing wrong says so");
  dialog = await show(clock, "diagnosis", true, undefined, links);
  check(dialog.querySelector("[data-diagnosis-offline]")?.textContent === td.offline, "With the plugin process not connected the diagnosis says it is not available");

  const guardEntry = entry("@ann/approval-guard", "审批守卫", "running");
  guardEntry.plugin.permissions = ["approvals:read", "approvals:decide"];
  dialog = await show(guardEntry, "overview");
  await until(() => Boolean(dialog.querySelector("[data-plugin-approval-grant='@ann/approval-guard']")), "the approval grant group");
  check(dialog.querySelector("[data-approval-grant-status]")?.getAttribute("data-approval-grant-status") === "none", "Approval decide starts ungranted by default");
  await click(dialog.querySelector("[data-action='open-approval-grant']"));
  await until(() => Boolean(document.querySelector("[data-approval-grant-modal='@ann/approval-guard']")), "the approval grant modal");
  const grantModal = document.querySelector<HTMLElement>("[data-approval-grant-modal='@ann/approval-guard']")!;
  check(
    Boolean(grantModal.querySelector<HTMLInputElement>("input[value='deny-only']:checked"))
      && Boolean(grantModal.querySelector("[data-grant-option='allow-session-and-deny']")?.textContent?.includes("手机上能让 Claude Code 和 Qoder CLI 在整个会话里不再问同一件事"))
      && Boolean(grantModal.querySelector("[data-approval-risk-warning]")?.textContent?.includes("等于你本人同意")),
    "The authorization modal defaults to deny-only, shows the third session-allow tier, and warns that plugin allow equals user allow",
  );
  await click(grantModal.querySelector("[data-action='confirm-approval-grant']"));
  await until(() => dialog.querySelector("[data-approval-grant-status]")?.getAttribute("data-approval-grant-status") === "deny-only", "the deny-only status");
  check(approvalGrants.get("@ann/approval-guard")?.level === "deny-only", "Confirming saves the selected deny-only grant");
  await click(dialog.querySelector("[data-action='open-approval-grant']"));
  await until(() => Boolean(document.querySelector("[data-approval-grant-modal='@ann/approval-guard']")), "the approval grant modal to reopen");
  const upgradeModal = document.querySelector<HTMLElement>("[data-approval-grant-modal='@ann/approval-guard']")!;
  await click(upgradeModal.querySelector("input[value='allow-and-deny']"));
  await click(upgradeModal.querySelector("[data-action='confirm-approval-grant']"));
  await until(() => dialog.querySelector("[data-approval-grant-status]")?.getAttribute("data-approval-grant-status") === "allow-and-deny", "the allow-and-deny status");
  check(approvalGrants.get("@ann/approval-guard")?.level === "allow-and-deny", "Switching to allow-and-deny upgrades the grant level");
  await click(dialog.querySelector("[data-action='open-approval-grant']"));
  await until(() => Boolean(document.querySelector("[data-approval-grant-modal='@ann/approval-guard']")), "the session grant modal");
  const sessionModal = document.querySelector<HTMLElement>("[data-approval-grant-modal='@ann/approval-guard']")!;
  await click(sessionModal.querySelector("input[value='allow-session-and-deny']"));
  await click(sessionModal.querySelector("[data-action='confirm-approval-grant']"));
  await until(() => dialog.querySelector("[data-approval-grant-status]")?.getAttribute("data-approval-grant-status") === "allow-session-and-deny", "the allow-session-and-deny status");
  check(approvalGrants.get("@ann/approval-guard")?.level === "allow-session-and-deny", "Switching to allow-session-and-deny saves the third tier");
  approvalRevoke.fails = true;
  await click(dialog.querySelector("[data-action='revoke-approval-grant']"));
  await until(() => Boolean(dialog.querySelector("[data-plugin-approval-grant] .plugin-panel__error-banner")?.textContent?.includes("没能保存")), "the unsaved revoke warning");
  check(Boolean(dialog.querySelector("[data-action='revoke-approval-grant']")), "A revoke that could not be saved says so and can be tried again");
  approvalRevoke.fails = false;
  await click(dialog.querySelector("[data-action='revoke-approval-grant']"));
  await until(() => dialog.querySelector("[data-approval-grant-status]")?.getAttribute("data-approval-grant-status") === "none", "the revoked status");
  check(!approvalGrants.has("@ann/approval-guard"), "Revoking removes the approval grant immediately");

  const readerEntry = entry("@ann/approval-reader", "审批观察者", "running");
  readerEntry.plugin.permissions = ["approvals:read"];
  dialog = await show(readerEntry, "overview");
  await until(() => Boolean(dialog.querySelector("[data-plugin-approval-grant='@ann/approval-reader']")), "the read-only approval group");
  check(
    !dialog.querySelector("[data-action='open-approval-grant']") && Boolean(dialog.querySelector("[data-plugin-approval-grant='@ann/approval-reader'] .plugin-callout")),
    "A plugin declaring only approvals:read shows a read-only notice without a grant button",
  );

  dialog = await show(clock, "settings");
  check(dialog.querySelector("[data-plugin-sections='@someone/clock']"), "Ends on the plugin's settings for the snapshot");

  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
