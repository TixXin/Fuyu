import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { ipc, locale, MB, PLUGIN, NORMAL, HOST } from "./pluginPageMocks";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { PluginHostView } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";

const { PluginDiagnosticsView } = await import("../../../src/desktop/ui/windows/settings/PluginDiagnosticsPage");
const { takePluginDetailRequest } = await import("../../../src/desktop/ui/windows/settings/pluginPageHandoff");
Object.defineProperty(navigator, "hardwareConcurrency", { configurable: true, value: 10 });

const t = TRANSLATIONS[locale].settings.pluginHost;
const NOW = HOST.startedAt + 65_000;
const bisectCalls: string[] = [];
const bisect = (off: readonly string[]) => (bisectCalls.push(off.join(",")), Promise.resolve({ off: [...off], unknown: [] }));
const plugins = [
  ...NORMAL.map((plugin) => (plugin.id === PLUGIN.weather.id && plugin.usage ? { ...plugin, displayName: { "zh-CN": "天气", en: "Weather" }, usage: { ...plugin.usage, heapBytes: 5.5 * MB, heapDeltaBytes: 1.8 * MB } } : plugin.usage ? { ...plugin, usage: { ...plugin.usage, heapBytes: 32 * 1024 } } : plugin)),
  { ...PLUGIN.feeds, usage: { ...PLUGIN.feeds.usage!, heapBytes: 2.1 * MB } },
  { ...PLUGIN.flaky, usage: { ...PLUGIN.flaky.usage!, heapBytes: 1.2 * MB } },
  { id: "agents", name: "agents", state: "running", kind: "builtin" as const, usage: { cpuMs: 900, calls: 300, applyMs: 1.2, timers: 2, listeners: 4, services: 1, clients: 0, errors: 0, heapBytes: 8.4 * MB } },
];
const MONITOR_HOST = { ...HOST, externalBytes: 6 * MB, arrayBuffersBytes: 4 * MB };
const STAGES: { key: string; title: string; view: PluginHostView; hostOff?: boolean }[] = [
  { key: "safe", title: "安全模式 / Safe mode", view: { connection: "open", plugins, host: { ...MONITOR_HOST, safe: "third-party" }, memory: { pid: HOST.pid, bytes: 25.2 * MB, measure: "private-working-set" }, safeMode: { mode: "third-party", cause: "shift", failures: 0 }, bisect } },
  { key: "running", title: "正常 / Running", view: { connection: "open", plugins, host: MONITOR_HOST, memory: null, safeMode: null, bisect } },
  { key: "offline", title: "连不上 / Offline", view: { connection: "reconnecting", plugins, host: MONITOR_HOST, memory: null, safeMode: null } },
  { key: "hostOff", title: "插件功能被关掉 / Plugins off", view: { connection: "closed", plugins: [], host: null, memory: null, safeMode: null }, hostOff: true },
];

const opened: string[] = [];
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 80) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const gallery = document.getElementById("gallery")!;
const stage = (key: string) => gallery.querySelector<HTMLElement>(`[data-stage='${key}']`)!;
const click = (element: Element | null | undefined) => act(async () => { if (!element) throw new Error("missing element to click"); (element as HTMLElement).click(); });
const results = document.getElementById("results")!;

try {
  for (const item of STAGES) {
    const host = document.createElement("section");
    host.className = "gallery__stage settings-stage";
    host.dataset.stage = item.key;
    const heading = document.createElement("h2");
    heading.className = "gallery__title";
    heading.textContent = item.title;
    const body = document.createElement("div");
    host.append(heading, body);
    gallery.append(host);
    await act(async () => {
      createRoot(body).render(
        <StrictMode>
          <I18nProvider>
            <PluginDiagnosticsView view={item.view} hostOff={item.hostOff} now={NOW} builtins={ipc.builtins} onOpenPage={(page) => opened.push(`${item.key}:${page}`)} />
          </I18nProvider>
        </StrictMode>,
      );
    });
    await settle();
  }
  const safe = stage("safe");
  const usage = safe.querySelector<HTMLElement>("[data-app-usage]");
  const groups = () => [...(usage?.querySelectorAll<HTMLElement>("[data-usage-group]") ?? [])].map((row) => `${row.dataset.usageGroup}:${row.querySelector(".app-usage__count")?.textContent}`).join("|");
  check(usage?.dataset.appUsage === "ready" && usage.querySelector("[data-usage='memory']")?.textContent === "340.0 MB" && groups() === `main:${t.page.diagnostics.self.processes(1)}|webview:${t.page.diagnostics.self.processes(2)}|other:${t.page.diagnostics.self.processes(1)}`,
    "The top card adds up Fuyu's own processes, web rendering included, in three groups");
  const referenceTrigger = usage?.querySelector<HTMLButtonElement>(".monitor-card__title .settings-info-hint__trigger");
  await act(async () => referenceTrigger?.click());
  const referenceText = document.querySelector("[data-usage-reference]")?.textContent ?? "";
  await act(async () => referenceTrigger?.click());
  check(!usage?.querySelector(".plugin-diag__status") && referenceText.includes("430 MB") && [t.page.diagnostics.self.memoryTitle, t.page.diagnostics.self.memoryTitleMac].includes(usage?.querySelector("[data-usage='memory']")?.closest(".plugin-metric")?.getAttribute("title") ?? ""), "It names the measure and gives the idle numbers to compare with");
  const allCpuReady = () => {
    const meters = [...gallery.querySelectorAll<HTMLElement>("[data-app-usage] [data-usage='cpu']")];
    return meters.length === STAGES.length && meters.every((meter) => meter.textContent === "0.0%");
  };
  for (let tries = 0; tries < 80 && !allCpuReady(); tries += 1) await settle(50);
  check(allCpuReady(), "CPU appears from the second reading on, counted from the time used between readings");
  check(safe.querySelector("[data-process='open']") && safe.querySelector("[data-measure='private-working-set']")?.textContent === "25.2 MB", "The process card shows memory measured by Fuyu and names the measure");
  check(stage("running").querySelector("[data-measure='rss']")?.textContent === "42.0 MB", "Without Fuyu's measurement it falls back to the process's own number");
  check(safe.querySelector("[data-banner='safe-mode']")?.textContent!.includes(t.page.banners.safeShift), "Safe mode is explained here too");
  const rows = () => [...safe.querySelectorAll<HTMLElement>("[data-diag-row]")];
  check(rows().length === 8 && rows()[0].dataset.diagRow === PLUGIN.flaky.id && rows()[1].dataset.diagRow === PLUGIN.feeds.id, "The module table starts with the eight busiest, errors first");
  await click(safe.querySelector("[data-action='diag-show-all']"));
  const ids = rows().map((row) => row.dataset.diagRow!);
  check(ipc.builtins.every((builtin) => ids.includes(builtin.id)) && ids.includes("@fuyu/weather") && !ids.includes("counter"), "Show all lists every built-in module next to installed plugins");
  const nameParts = (id: string) => [...(safe.querySelector(`[data-diag-row='${id}'] .plugin-diag__name`)?.querySelectorAll(".plugin-diag__id, .plugin-diag__name-text") ?? [])].map((part) => part.textContent).join("|");
  check(nameParts("agents") === `@fuyu/agents|${t.builtinNames.agents}` && nameParts(PLUGIN.weather.id) === `${PLUGIN.weather.id}|${locale === "en" ? "Weather" : "天气"}` && nameParts(PLUGIN.feeds.id) === `${PLUGIN.feeds.id}|${PLUGIN.feeds.name}`, "Every row shows its id, then its display name when it has one");
  await click(safe.querySelector("[data-diag-row='agents']"));
  check(opened.includes("safe:agents"), "Clicking a built-in module opens its own settings page");
  await click(safe.querySelector(`[data-diag-row='${PLUGIN.feeds.id}']`));
  const request = takePluginDetailRequest();
  check(opened.includes("safe:pluginsV3") && request?.id === PLUGIN.feeds.id && request.tab === "activity", "Clicking a plugin opens its activity on the plugin page");
  await click(safe.querySelector("[data-action='diag-show-all']"));

  await click(safe.querySelector("[data-monitor-filter='issues']"));
  check(rows().length === 2 && rows()[0].dataset.diagRow === PLUGIN.flaky.id && rows()[1].dataset.diagRow === PLUGIN.feeds.id, "The issues filter narrows the table to failing or erroring modules");
  await click(safe.querySelector("[data-monitor-filter='plugins']"));
  check(rows().some((row) => row.dataset.diagRow === PLUGIN.weather.id) && !rows().some((row) => row.dataset.diagRow === "agents" || row.dataset.diagRow === "todos"), "The plugins filter hides built-in modules");
  await click(safe.querySelector("[data-monitor-filter='all']"));
  await click(safe.querySelector("[data-monitor-sort='cpu']"));
  check(rows()[0].dataset.diagRow === "agents", "Sorting by CPU puts the busiest module first");
  await click(safe.querySelector("[data-monitor-sort='memory']"));
  check(rows()[0].dataset.diagRow === "agents" && rows()[1].dataset.diagRow === PLUGIN.weather.id, "Sorting by JS heap puts the heaviest sampled modules first");
  check(Boolean(safe.querySelector(`[data-diag-row='${PLUGIN.weather.id}'] [data-heap-growth]`)), "A plugin growing by more than 1 MB shows a growth pill");
  await click(safe.querySelector("[data-monitor-sort='errors']"));
  check(rows()[0].dataset.diagRow === PLUGIN.flaky.id, "Sorting by errors returns failing modules to the top");

  await click(stage("running").querySelector("[data-action='bisect-start']"));
  await settle();
  check(stage("running").querySelector("[data-bisect-phase='testing']") && bisectCalls.length === 1 && !bisectCalls[0].includes("agents"), "Bisect switches off half of your plugins and leaves built-in modules alone");
  const answers = () => [...stage("running").querySelectorAll<HTMLButtonElement>("[data-bisect-phase] .plugin-btn")];
  for (let guard = 0; guard < 8 && stage("running").querySelector("[data-bisect-phase='testing']"); guard += 1) {
    await click(answers().find((button) => button.textContent === t.bisect?.stillBroken));
    await settle();
  }
  check(stage("running").querySelector("[data-bisect-phase='found'], [data-bisect-phase='clear']"), "Answering narrows it down to one plugin or clears them all");
  await click(answers().find((button) => button.textContent === t.bisect?.restore));
  await settle();
  check(stage("running").querySelector("[data-bisect-phase='idle']") && bisectCalls[bisectCalls.length - 1] === "", "Finishing turns everything back on");
  check(!stage("offline").querySelector("[data-action='bisect-start']:not(:disabled)") && stage("offline").querySelector("[data-process='reconnecting']"), "While the plugin process is away, bisect is unavailable and the card says it is reconnecting");
  check(!stage("hostOff").querySelector("[data-diag-row^='@']") && stage("hostOff").querySelector("[data-diag-row='todos']"), "With plugins off the table still lists built-in modules");

  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
