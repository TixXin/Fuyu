import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { configCalls, HOST, ipc, locale, PLUGIN, held, market } from "./pluginPageMocks";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { PluginHostHandlers, PluginHostView, PluginStatus } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";

const { PluginSettingsHubPage, PluginSettingsHubView } = await import("../../../src/desktop/ui/windows/settings/PluginSettingsHubPage");
const { PluginsSettingsPage } = await import("../../../src/desktop/ui/windows/settings/PluginsSettingsPage");
const { PluginMarketPage } = await import("../../../src/desktop/ui/windows/settings/PluginMarketPage");
const { takePluginDetailRequest } = await import("../../../src/desktop/ui/windows/settings/pluginPageHandoff");

market.reach = true;
const open = (plugins: PluginStatus[]): PluginHostView => ({ connection: "open", plugins, host: HOST, memory: null, safeMode: null });
const INSTALLED: PluginStatus[] = [{ ...PLUGIN.weather, setup: { hint: { "zh-CN": "选一个城市", en: "Pick a city" } } }, PLUGIN.clock, PLUGIN.gadget, PLUGIN.pomodoro, PLUGIN.feeds];

interface Stage { key: string; title: string; view: PluginHostView; hostOff?: boolean; narrow?: boolean; stagedMigration?: boolean | string }
const STAGES: Stage[] = [
  { key: "wide", title: "宽窗口 / Wide", view: open(INSTALLED) },
  { key: "narrow", title: "窄窗口 / Narrow", view: open(INSTALLED), narrow: true },
  { key: "safe", title: "安全模式 / Safe mode", view: { ...open(INSTALLED.map(held)), host: { ...HOST, safe: "third-party" }, safeMode: { mode: "third-party", cause: "failures", failures: 2 } } },
  { key: "staged", title: "迁移预装 / Staged builtin migration", view: open(INSTALLED), stagedMigration: true },
  { key: "empty", title: "没装插件 / Empty", view: open([PLUGIN.counter]) },
  { key: "hostOff", title: "插件功能被关掉 / Plugins off", view: { connection: "closed", plugins: [], host: null, memory: null, safeMode: null }, hostOff: true },
];

const opened: string[] = [];
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 60) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const gallery = document.getElementById("gallery")!;
const stage = (key: string) => gallery.querySelector<HTMLElement>(`[data-stage='${key}']`)!;
const within = (key: string, selector: string) => stage(key).querySelector<HTMLElement>(selector);
const item = (key: string, id: string) => within(key, `.plugin-hub__item[data-plugin='${id}']`);
const shown = (element: Element | null) => Boolean(element) && getComputedStyle(element!).display !== "none";
const click = (element: Element | null | undefined) => act(async () => { if (!element) throw new Error("missing element to click"); (element as HTMLElement).click(); });
const type = async (input: HTMLInputElement, value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setter.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
};
const results = document.getElementById("results")!;

const roots = new Map<string, ReturnType<typeof createRoot>>();
async function mount(item: Stage) {
  const existing = gallery.querySelector<HTMLElement>(`[data-stage='${item.key}']`);
  if (existing) {
    await act(async () => { roots.get(item.key)?.unmount(); });
    existing.remove();
  }
  const host = document.createElement("section");
  host.className = `gallery__stage settings-stage${item.narrow ? " gallery__stage--narrow" : ""}`;
  host.dataset.stage = item.key;
  const title = document.createElement("h2");
  title.className = "gallery__title";
  title.textContent = item.title;
  const body = document.createElement("div");
  host.append(title, body);
  gallery.append(host);
  const root = createRoot(body);
  roots.set(item.key, root);
  market.stagedMigrations = item.stagedMigration ?? false;
  await act(async () => {
    root.render(
      <StrictMode>
        <I18nProvider>
          <PluginSettingsHubView view={item.view} hostOff={item.hostOff} onOpenPage={(page) => opened.push(`${item.key}:${page}`)} />
        </I18nProvider>
      </StrictMode>,
    );
  });
  await settle(80);
  market.stagedMigrations = false;
}

try {
  for (const item of STAGES) await mount(item);

  check(within("wide", ".plugin-hub__items:not(.plugin-hub__items--muted)")?.querySelectorAll(".plugin-hub__item").length === 3, "Wide: plugins with settings are listed together");
  const muted = [...stage("wide").querySelectorAll<HTMLElement>("[data-group='no-settings'] .plugin-hub__item")].map((element) => element.dataset.plugin).sort();
  check(muted.join(",") === "@fuyu/pomodoro,@someone/clock", "and plugins without settings sit in their own group at the bottom");
  check(!gallery.querySelector(".plugin-hub__item[data-plugin='counter']"), "Built-in modules are not listed");
  check(item("wide", "@fuyu/weather")?.getAttribute("aria-current") === "true" && within("wide", ".plugin-hub__detail")?.dataset.plugin === "@fuyu/weather", "The plugin waiting for setup is shown first");
  check(shown(within("wide", ".plugin-hub__list")) && shown(within("wide", ".plugin-hub__detail")) && !shown(within("wide", ".plugin-hub__back")), "Wide: list and settings show side by side without a back button");
  check(within("wide", ".plugin-hub__detail [data-note='setup']") && within("wide", "[data-schema-field='autoRefresh']"), "The settings pane shows the setup hint and the plugin's own form");
  const hubSwitch = within("wide", "[data-schema-field='autoRefresh'] input[role='switch']") as HTMLInputElement | null;
  check(Boolean(hubSwitch) && hubSwitch!.checked === true, "Wide: weather plugin setting switch starts checked");
  await click(hubSwitch);
  await settle();
  check(hubSwitch!.checked === false && configCalls.includes('set:@fuyu/weather:{"autoRefresh":false}'), "Wide: toggling a setting in the hub saves via pluginConfigV1.set");
  await click(hubSwitch);
  await settle();
  check(hubSwitch!.checked === true, "Wide: toggling the setting back restores its original state");

  await click(item("wide", "@me/gadget"));
  await settle();
  check(within("wide", ".plugin-hub__detail")?.dataset.plugin === "@me/gadget" && within("wide", "[data-hub-off]") && within("wide", ".plugin-hub__body--off"), "A turned-off plugin says its settings apply once it is on");

  await click(item("wide", "@someone/feeds"));
  await settle();
  check(within("wide", ".plugin-hub__detail [data-note='failed'] [data-row-action='restart']"), "A failed plugin offers a restart");
  await click(within("wide", "[data-action='open-detail']"));
  check(opened.includes("wide:pluginsV3") && takePluginDetailRequest()?.id === "@someone/feeds", "Open in Plugins jumps to that plugin's detail on the Plugins page");

  await click(item("wide", "@someone/clock"));
  await settle();
  check(within("wide", ".plugin-hub__detail")?.dataset.plugin === "@someone/clock", "A plugin without settings can still be opened");

  await type(within("wide", ".plugin-hub__list input")! as HTMLInputElement, "pomodoro");
  check(stage("wide").querySelectorAll(".plugin-hub__item").length === 1 && item("wide", "@fuyu/pomodoro"), "Search narrows the list");
  await type(within("wide", ".plugin-hub__list input")! as HTMLInputElement, "zzqx-no-match");
  check(stage("wide").querySelectorAll(".plugin-hub__item").length === 0, "Unmatched search empties the plugin list");
  await type(within("wide", ".plugin-hub__list input")! as HTMLInputElement, "");
  check(stage("wide").querySelectorAll(".plugin-hub__item").length === 5, "Clearing search restores all installed plugins");

  check(shown(within("narrow", ".plugin-hub__list")) && !shown(within("narrow", ".plugin-hub__detail")), "Narrow: the list shows first");
  await click(item("narrow", "@fuyu/weather"));
  check(!shown(within("narrow", ".plugin-hub__list")) && shown(within("narrow", ".plugin-hub__detail")) && shown(within("narrow", ".plugin-hub__back")), "picking a plugin opens its settings with a back button");
  await click(within("narrow", ".plugin-hub__back"));
  check(shown(within("narrow", ".plugin-hub__list")) && !shown(within("narrow", ".plugin-hub__detail")), "and back returns to the list");
  await click(item("narrow", "@someone/feeds"));
  const spills = [...stage("narrow").querySelectorAll<HTMLElement>(":is(.plugin-hub__detail, .plugin-hub__head, .plugin-note, .plugin-hub__foot)")].filter((element) => element.scrollWidth > element.clientWidth + 1);
  check(spills.length === 0, spills.length ? `Narrow: ${spills.map((element) => element.className).join(", ")} spill out sideways at 340 px` : "Narrow: nothing spills out sideways at 340 px");

  check(within("safe", "[data-banner='safe-mode'] [data-action='leave-safe-mode']"), "Safe mode: the page says why plugins did not start and offers to leave safe mode");
  check(within("safe", ".plugin-hub__detail [data-hub-safe]") && !within("safe", ".plugin-hub__detail [data-settings-off]")?.offsetParent, "and a held plugin explains its settings page opens once safe mode is left");
  const safeStage = STAGES.find((entry) => entry.key === "safe")!;
  await click(within("safe", "[data-banner='safe-mode'] [data-action='leave-safe-mode']"));
  await settle();
  check(
    ipc.calls.includes("leave-safe")
      && (within("safe", "[data-banner='safe-mode'] [data-action='leave-safe-mode']") as HTMLButtonElement | null)?.disabled === true,
    "Safe mode: clicking leave safe mode invokes exit_plugin_safe_mode and disables the button while pending",
  );
  const beforeSafe = stage("safe").nextSibling;
  await mount(safeStage);
  if (beforeSafe) gallery.insertBefore(stage("safe"), beforeSafe);

  check(within("empty", "[data-hub='empty']"), "With no plugins installed the page points to the market");
  const stagedCopy = TRANSLATIONS[locale].settings.pluginHost;
  const expectedStagedHubText = stagedCopy.page.stagedMigration.status(stagedCopy.builtinNames["desktop-widgets"]);
  const stagedItem = within("staged", "[data-group='staged-migration'] .plugin-hub__item[data-plugin='@fuyu/base-desktop-widgets']");
  check(
    Boolean(stagedItem)
      && Boolean(stagedItem?.textContent?.includes(expectedStagedHubText))
      && item("staged", "@fuyu/weather")?.getAttribute("aria-current") === "true"
      && !within("wide", "[data-group='staged-migration']"),
    "Plugin settings hub lists stage-1 pending builtin migration targets in a separate bottom group with their built-in status",
  );
  await click(stagedItem);
  await settle();
  const stagedDetail = within("staged", "[data-hub-staged='desktop-widgets']");
  check(
    Boolean(stagedDetail)
      && Boolean(stagedDetail?.textContent?.includes(expectedStagedHubText))
      && !within("staged", ".plugin-hub__detail .settings-switch"),
    "Selecting a stage-1 migration target in Plugin settings explains that the built-in feature runs it without an enable switch",
  );
  await click(stagedDetail?.querySelector("[data-action='manage-staged-builtin']"));
  check(opened.includes("staged:appearance"), "Manage in Plugin settings hub jumps to the built-in Desktop widgets settings page");
  await mount({ key: "staged-rollback", title: "回滚迁移 / Rolled-back migration", view: open(INSTALLED), stagedMigration: "rolled-back" });
  const rolledBackText = stagedCopy.page.stagedMigration.status(stagedCopy.builtinNames["desktop-widgets"], "rolledBack");
  check(
    Boolean(within("staged-rollback", "[data-group='staged-migration'] .plugin-hub__item[data-plugin='@fuyu/base-desktop-widgets']")?.textContent?.includes(rolledBackText)),
    "Plugin settings hub surfaces rolled-back migration targets with rolled-back built-in copy instead of dropping them",
  );
  await act(async () => { roots.get("staged-rollback")?.unmount(); });
  stage("staged-rollback").remove();
  const emptyCta = within("empty", "[data-hub='empty'] button");
  if (emptyCta) await click(emptyCta);
  check(opened.some((entry) => entry.startsWith("empty:")), "Empty state CTA navigates to the plugin market");
  check(within("hostOff", "[data-hub='off']"), "With plugins off the page says why and links to the Plugins page");
  const hostOffCta = within("hostOff", "[data-hub='off'] button");
  if (hostOffCta) await click(hostOffCta);
  check(opened.includes("hostOff:pluginsV3"), "Host-off CTA navigates to the Plugins page");

  const slowText = TRANSLATIONS[locale].settings.pluginHost.startingSlow;
  const realSetTimeout = window.setTimeout;
  const longWaits = new Set<() => void>();
  window.setTimeout = ((run: () => void, ms?: number, ...rest: unknown[]) => {
    if (ms !== 30_000) return realSetTimeout(run, ms, ...rest);
    longWaits.add(run);
    return realSetTimeout(() => undefined, 0);
  }) as typeof window.setTimeout;
  for (const [name, Page] of [["Plugins", PluginsSettingsPage], ["Plugin settings", PluginSettingsHubPage], ["Plugin market", PluginMarketPage]] as const) {
    const body = document.createElement("div");
    gallery.append(body);
    const root = createRoot(body);
    let handlers: PluginHostHandlers | null = null;
    longWaits.clear();
    const connect = (given: PluginHostHandlers) => {
      handlers = given;
      given.onState("connecting");
      given.onState("reconnecting");
      return { close: () => undefined };
    };
    await act(async () => root.render(<I18nProvider><Page connect={connect} /></I18nProvider>));
    await settle(80);
    check(!body.querySelector("[data-banner='offline']"), `${name}: a host that has not started yet is not reported as a lost connection`);
    check(!body.textContent?.includes(slowText), `${name}: the first 30 seconds only say it is loading`);
    await act(async () => { for (const run of [...longWaits]) run(); });
    check(body.querySelector("[data-host-loading='slow']")?.textContent === slowText, `${name}: after 30 seconds it says plugins are starting slower than usual`);
    await act(async () => {
      handlers!.onSnapshot({ plugins: INSTALLED, host: HOST });
      handlers!.onState("open");
    });
    await settle(80);
    check(!body.textContent?.includes(slowText), `${name}: the line goes away once the host is up`);
    if (name === "Plugins") {
      await act(async () => handlers!.onState("reconnecting"));
      check(body.querySelector("[data-banner='offline']"), "Plugins: losing a host that was up is still reported");
    }
    await act(async () => root.unmount());
    body.remove();
  }
  window.setTimeout = realSetTimeout;

  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
