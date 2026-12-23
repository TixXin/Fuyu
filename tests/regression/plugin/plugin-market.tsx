import { act, StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { ipc, locale, market, NORMAL, HOST } from "./pluginPageMocks";
import { ICON_SVG, MARKET_BUNDLES, MARKET_PLUGINS, marketFixture, REMOTE_ICON, RSS_DETAILS, TOOLBOX_PACKAGE } from "./pluginMarketFixtures";
import { checkDetailLead, checkMarketDiscovery, checkUnifiedCardLayout } from "./pluginMarketCurationChecks";
import { checkManualSignatureModals } from "./pluginMarketSignatureChecks";
import { checkMarketDependents } from "./pluginMarketDependents";
import { loadPinyin } from "../../../src/desktop/ui/lib/pinyin/pinyin";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { PluginHostConnector } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";
import type { PluginMarketViewProps } from "../../../src/desktop/ui/windows/settings/PluginMarketView";
import { registerDesktopWidgetsSettingsBridge } from "../../../src/desktop/ui/features/desktop-widgets/plugin/settings";
const { PluginMarketPage } = await import("../../../src/desktop/ui/windows/settings/PluginMarketPage");
const { PluginMarketView } = await import("../../../src/desktop/ui/windows/settings/PluginMarketView");
const { PluginMarketHeaderActions } = await import("../../../src/desktop/ui/windows/settings/PluginMarketHeaderActions");
const { PluginsSettingsPage } = await import("../../../src/desktop/ui/windows/settings/PluginsSettingsPage");
const { requestMarketView, requestPluginDetail } = await import("../../../src/desktop/ui/windows/settings/pluginPageHandoff");
const { SettingsSidebar } = await import("../../../src/desktop/ui/windows/settings/SettingsSidebar");
await import("../../../src/desktop/ui/windows/settings/slots/categories");
registerDesktopWidgetsSettingsBridge();
const text = TRANSLATIONS[locale].settings.pluginHost.marketPage;
const zh = locale === "zh-CN";
const connect: PluginHostConnector = (handlers) => { handlers.onState("open"); handlers.onSnapshot({ plugins: NORMAL, host: HOST }); return { close: () => undefined }; };
const opened: string[] = [];
const messages: string[] = [];
const check = (condition: unknown, message: string) => { if (!condition) throw new Error(message); messages.push(`PASS ${message}`); };
const settle = (ms = 80) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const gallery = document.getElementById("gallery")!;
const results = document.getElementById("results")!;
const click = (element: Element | null | undefined) => act(async () => { if (!element) throw new Error("missing element to click"); (element as HTMLElement).click(); });
const press = (element: Element, key: string) => act(async () => { element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });
const type = async (input: HTMLInputElement, value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setter.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
};
const waitFor = async <T,>(find: () => T | null | undefined, what: string): Promise<T> => {
  for (let i = 0; i < 60; i += 1) {
    const found = find();
    if (found) return found;
    await settle(50);
  }
  throw new Error(`timed out waiting for ${what}`);
};

async function mount(key: string, title: string, node: ReactNode, narrow = false) {
  const host = Object.assign(document.createElement("section"), { className: `gallery__stage settings-stage${narrow ? " gallery__stage--narrow" : ""}` });
  host.dataset.stage = key;
  const body = document.createElement("div");
  host.append(Object.assign(document.createElement("h2"), { className: "gallery__title", textContent: title }), body);
  gallery.append(host);
  const root = createRoot(body);
  await act(async () => { root.render(<StrictMode><I18nProvider>{node}</I18nProvider></StrictMode>); });
  await settle(120);
  return { stage: host, unmount: async () => { await act(async () => root.unmount()); host.remove(); } };
}
const view = (key: string, title: string, props: Partial<PluginMarketViewProps> = {}, narrow = false) =>
  mount(key, title, <PluginMarketView host="open" followRequests={false} snapshot={marketFixture()} onRefresh={() => market.calls.push("view-refresh")} onOpenPage={(page) => opened.push(`view:${page}`)} {...props} />, narrow);
const card = (stage: ParentNode, name: string) => stage.querySelector<HTMLElement>(`[data-market-plugin='${name}']`);
const modal = (selector: string) => waitFor(() => document.querySelector<HTMLElement>(selector), selector);
const cards = (stage: ParentNode, section: string) => [...stage.querySelectorAll(`[data-market-section='${section}'] [data-market-plugin]`)].map((item) => item.getAttribute("data-market-plugin"));

market.details["@fuyu/rss"] = RSS_DETAILS;
const TRY_ID = "ab".repeat(32);
market.tries["@fuyu/rss"] = { id: TRY_ID, version: "1.5.0" };
market.details["@someone/clock"] = { ...RSS_DETAILS, name: "@someone/clock", official: false };
market.media[REMOTE_ICON] = ICON_SVG;

try {
  const browse = await view("browse", zh ? "浏览：可更新、还没装的、已安装" : "Browse: updates, not installed, installed");
  const { stage } = browse;
  check(!/v3|第 3 版/i.test(stage.textContent!), "The market page never mentions the plugin platform's version");
  check(stage.querySelector("[data-market-update='@fuyu/github-notify']") && stage.querySelector("[data-market-update='@lin-dev/pomo-stats']") && !card(stage, "@fuyu/github-notify"), "Plugins with an update are listed once, in the updates section");
  check(stage.querySelector("[data-market-scope='curated']")?.getAttribute("aria-pressed") === "true" && stage.querySelector("[data-market-scope='all']")?.getAttribute("aria-pressed") === "false", "The market opens on the Curated scope by default with All as the secondary toggle");
  check(cards(stage, "fresh").length === 5 && !card(stage, "@ryo/clip-sync") && !card(stage, "@kai/vscode-status") && !card(stage, "@mio/focus-sync") && stage.querySelector("[data-market-more-all='4'] [data-action='market-show-all']"), "Curated view shows runnable official and vetted plugins only, offering a one-click jump to the 4 remaining plugins in All");
  checkUnifiedCardLayout(stage, check);
  const curatedChips = [...stage.querySelectorAll(".market-toolbar [data-market-category]")].map((chip) => ({ id: chip.getAttribute("data-market-category"), count: Number(chip.querySelector(".plugin-chip__count")?.textContent) }));
  const curatedSum = curatedChips.filter((chip) => chip.id !== "all").reduce((sum, chip) => sum + chip.count, 0);
  check(curatedChips[0].id === "all" && curatedChips[0].count === 8 && curatedSum === 8, `Curated category chips count only curated plugins and add up cleanly (${curatedSum} of 8)`);
  await click(stage.querySelector("[data-action='market-show-all']"));
  check(stage.querySelector("[data-market-scope='all']")?.getAttribute("aria-pressed") === "true" && cards(stage, "fresh").length === 9 && !stage.querySelector("[data-market-section^='group:']"), "Switching to All reveals newly listed and incompatible plugins as one flat list");
  check(card(stage, "@ryo/clip-sync")?.querySelector("[data-publisher-avatar='ryo'] img")?.getAttribute("src") === "https://avatars.githubusercontent.com/ryo?s=32" && !card(stage, "@fuyu/rss")?.querySelector("[data-publisher-avatar]") && card(stage, "@ryo/clip-sync")?.querySelector("[data-market-tag='fresh']")?.textContent === text.card.freshTag, "Third-party cards show the publisher's GitHub avatar and fresh-release tag; official ones keep the check mark only");
  const ownedToggle = stage.querySelector<HTMLElement>("[data-market-section='installed'] [data-action='market-toggle-installed']")!;
  check(ownedToggle.getAttribute("aria-expanded") === "false" && ownedToggle.textContent!.includes(text.sections.installed(1)) && !card(stage, "@fuyu/weather"), "Installed plugins are folded into one line that says how many there are, not shown as cards again");
  check(stage.querySelector("[data-market-section='updates']")?.compareDocumentPosition(stage.querySelector("[data-market-section='fresh']")!) === Node.DOCUMENT_POSITION_FOLLOWING && stage.querySelector("[data-market-section='fresh']")?.compareDocumentPosition(stage.querySelector("[data-market-section='installed']")!) === Node.DOCUMENT_POSITION_FOLLOWING, "Updates come first, then what is not installed, and the installed line sits at the bottom");
  await click(ownedToggle);
  check(ownedToggle.getAttribute("aria-expanded") === "true" && card(stage, "@fuyu/weather")?.classList.contains("market-owned__row") && !card(stage, "@fuyu/weather")?.querySelector(".market-cover, .market-card__desc"), "Unfolding it lists installed plugins one to a row");
  const grid = getComputedStyle(stage.querySelector(".market-grid")!).gridTemplateColumns.split(" ").length;
  check(grid === 2, `Cards sit two to a row (got ${grid})`);
  check(card(stage, "@fuyu/rss")?.querySelector("[data-official]")?.getAttribute("title") === text.card.officialTitle && !card(stage, "@fuyu/rss")?.querySelector(".plugin-badge"), "Official plugins carry a check mark that says the Fuyu team published them, not an Official badge");
  check(!card(stage, "@ryo/clip-sync")?.querySelector("[data-official]") && card(stage, "@ryo/clip-sync")?.querySelector(".market-card__sub > span:last-child")?.textContent!.startsWith("ryo"), "Third-party plugins have no check mark and name their publisher");
  check(!stage.querySelector("[data-new]"), "Before the market has been open a month no plugin is marked new");
  check(card(stage, "@fuyu/rss")?.querySelector<HTMLImageElement>(".plugin-icon__img")?.getAttribute("src") === ICON_SVG, "A plugin with an icon shows its own icon");
  await waitFor(() => card(stage, "@fuyu/page-summary")?.querySelector<HTMLImageElement>(".plugin-icon__img")?.getAttribute("src") === ICON_SVG, "an icon at a market address to come from the local copy, not the network");
  await waitFor(() => !card(stage, "@fuyu/weather")?.querySelector(".plugin-icon__img"), "the broken weather icon to fall back");
  check(card(stage, "@fuyu/weather")?.querySelector(".plugin-icon")?.textContent === (zh ? "天" : "W") && card(stage, "@ryo/clip-sync")?.querySelector(".plugin-icon")?.textContent === (zh ? "剪" : "C"), "A plugin whose icon fails to load, or that has none, shows its first letter");
  check(card(stage, "@fuyu/rss")?.querySelector(".market-card__facts")?.textContent === text.card.network && !/权限|permission/i.test(stage.querySelector(".market-grid")?.textContent ?? ""), "Cards say whether the plugin uses the network and never count permissions");
  check(card(stage, "@kai/vscode-status")?.textContent!.includes(text.card.needsFuyu(">=0.40.0")) && card(stage, "@kai/vscode-status")?.querySelector("[data-action='market-go-update']") && !card(stage, "@kai/vscode-status")?.querySelector("[data-action='market-install']"), "A plugin this Fuyu cannot run says which version it needs and offers to update Fuyu instead of installing");
  await click(card(stage, "@kai/vscode-status")?.querySelector("[data-action='market-go-update']"));
  check(opened.includes("view:about"), "Updating Fuyu opens the About page");
  check(card(stage, "@fuyu/weather")?.querySelector("[data-action='market-manage']"), "An installed plugin offers Manage");
  check(card(stage, "@fuyu/weather")?.querySelector("[data-action='market-open-on-island']")?.textContent === text.card.openOnIsland && !card(stage, "@fuyu/rss")?.querySelector("[data-action='market-open-on-island']"), "An installed plugin with an island page also offers Open on island; one that is not installed does not");
  await click(card(stage, "@fuyu/weather")?.querySelector("[data-action='market-open-on-island']"));
  check(ipc.calls.includes(`island:island-open-plugin-page:{"pluginId":"@fuyu/weather"}`) && !document.querySelector("[data-market-detail-modal]"), "Open on island asks the island to expand on that plugin's page, without opening the detail");
  const rssCard = card(stage, "@fuyu/rss")!;
  const rssCover = rssCard.querySelector<HTMLElement>(".market-cover")!;
  const rssShot = await waitFor(() => rssCover.querySelector<HTMLImageElement>("img.market-cover__shot[src]"), "the RSS cover screenshot");
  check(rssCover.dataset.marketCover === "3" && rssCover.querySelector(".market-cover__count")?.textContent === text.card.shotCount(3), "A card with screenshots shows the first one on its cover and how many there are");
  check(card(stage, "@fuyu/page-summary")?.querySelector("[data-market-cover='1']") && !card(stage, "@fuyu/page-summary")?.querySelector(".market-cover__count"), "With a single screenshot there is no count");
  const coverBox = rssCover.getBoundingClientRect();
  const cardBox = rssCard.getBoundingClientRect();
  const shotBox = rssShot.getBoundingClientRect();
  check(coverBox.width >= cardBox.width - 2 && coverBox.bottom <= rssCard.querySelector(".market-card__head")!.getBoundingClientRect().top && shotBox.width >= 240, `The cover runs across the top of the card and shows the screenshot much larger than the old 108px thumbnail (${Math.round(shotBox.width)}px)`);
  check(rssCover.dataset.tint === "#f59e0b" && rssCover.style.getPropertyValue("--market-tint") === "#f59e0b" && getComputedStyle(rssCover).backgroundColor !== getComputedStyle(card(stage, "@ryo/clip-sync")!.querySelector(".market-cover")!).backgroundColor, "The cover is tinted with the main colour read from the plugin's icon");
  const plainCover = card(stage, "@fuyu/devices")!.querySelector<HTMLElement>(".market-cover")!;
  check(plainCover.dataset.marketCover === "0" && !plainCover.dataset.tint && plainCover.querySelector(".plugin-icon")?.textContent === (zh ? "设" : "D") && Math.abs(plainCover.getBoundingClientRect().height - coverBox.height) < 1, "A card without screenshots or an icon keeps a neutral cover of the same height with its first letter");
  const chips = [...stage.querySelectorAll(".market-toolbar [data-market-category]")].map((chip) => ({ id: chip.getAttribute("data-market-category"), count: Number(chip.querySelector(".plugin-chip__count")?.textContent) }));
  const chipSum = chips.filter((chip) => chip.id !== "all").reduce((sum, chip) => sum + chip.count, 0);
  check(chips[0].id === "all" && chips[0].count === MARKET_PLUGINS.length && chipSum === MARKET_PLUGINS.length, `Each plugin counts once, under its first category, so the categories add up to All (${chipSum} of ${MARKET_PLUGINS.length})`);
  await click(stage.querySelector("[data-market-scope='curated']"));
  check(stage.querySelector("[data-market-scope='curated']")?.getAttribute("aria-pressed") === "true" && cards(stage, "fresh").length === 5, "Switching back to Curated restores the vetted default view");

  const DAY = 24 * 60 * 60 * 1000;
  const ago = (days: number) => new Date(Date.now() - days * DAY).toISOString();
  const settled = await view("browse-month", zh ? "浏览：市场上线一个多月后" : "Browse: the market has been open over a month", {
    initialScope: "all",
    snapshot: marketFixture({ marketSince: ago(60), plugins: MARKET_PLUGINS.map((item) => ({ ...item, firstPublishedAt: ago(item.name === "@ryo/clip-sync" ? 2 : 40) })) }),
  });
  const marked = [...settled.stage.querySelectorAll("[data-new]")].map((item) => item.closest("[data-market-plugin]")?.getAttribute("data-market-plugin"));
  check(marked.join() === "@ryo/clip-sync" && card(settled.stage, "@ryo/clip-sync")?.querySelector("[data-new]")?.textContent === text.card.isNew, "Once the market is a month old only plugins first listed in the last 14 days are marked new");

  const narrow = await view("browse-narrow", zh ? "浏览（窄窗口）" : "Browse (narrow window)", {}, true);
  check(getComputedStyle(narrow.stage.querySelector(".market-grid")!).gridTemplateColumns.split(" ").length === 1, "A narrow window has one card per row");
  await click(narrow.stage.querySelector("[data-action='market-toggle-installed']"));
  const narrowRow = card(narrow.stage, "@fuyu/weather")!;
  check(narrowRow.scrollWidth <= narrowRow.clientWidth && narrowRow.querySelector("[data-action='market-manage']") && narrowRow.querySelector("[data-action='market-open-on-island']") && card(narrow.stage, "@fuyu/rss")!.querySelector(".market-cover")!.getBoundingClientRect().width <= card(narrow.stage, "@fuyu/rss")!.getBoundingClientRect().width, "In a narrow window the cover stays inside the card and an installed row still fits Manage and Open on island");

  const allOwned = await view("browse-all-installed", zh ? "浏览：全都装了" : "Browse: everything installed", {
    snapshot: marketFixture({ plugins: MARKET_PLUGINS.filter((item) => item.install && !item.blocked).map((item) => ({ ...item, installedVersion: item.install!.version, enabled: true, source: "market" as const, autoUpdate: null, manual: null })) }),
  });
  check(allOwned.stage.querySelector("[data-market-allset]") && !allOwned.stage.querySelector("[data-market-section='fresh']") && allOwned.stage.querySelector("[data-action='market-toggle-installed']")?.getAttribute("aria-expanded") === "true" && !allOwned.stage.querySelector(".market-card"), "With everything installed the market says so and lists the installed rows unfolded, with no cards");

  const search = await view("search", zh ? "搜索" : "Search", { initialQuery: "sync" });
  check(cards(search.stage, "results").sort().join() === "@fuyu/devices,@mio/focus-sync,@ryo/clip-sync,@tara/linear", "Searching matches names and descriptions and lists only those plugins under a result count");

  const pinyin = await view("search-pinyin", zh ? "搜索：拼音和关键词" : "Search: pinyin and keywords", { initialQuery: "hjy" });
  const input = pinyin.stage.querySelector<HTMLInputElement>(".market-toolbar input")!;
  const found = (query: string, expected: string) => type(input, query).then(() => waitFor(() => cards(pinyin.stage, "results").join() === expected, `"${query}" to find ${expected}`));
  check(await type(input, "tianqi").then(() => act(async () => loadPinyin())), "Searching in Latin letters loads the pinyin dictionary");
  check(await found("tianqi", "@fuyu/weather") && await found("tq", "@fuyu/weather"), "Searching by full pinyin or by initials finds a plugin by its Chinese name");
  check(await found("forecast", "@fuyu/weather") && await found("环境音", "@nori/focus-sounds") && await found("hjy", "@nori/focus-sounds"), "Searching a manifest keyword, or its pinyin, finds the plugin even though the name and description do not say it");
  check(await found("天气预报怎么看", "@fuyu/weather"), "A longer query that contains the plugin's name still finds it");
  await found("tianqi", "@fuyu/weather");

  const none = await view("noresult", zh ? "搜索无结果" : "No results", { initialQuery: zh ? "股票行情" : "stock ticker" });
  check(none.stage.querySelector("[data-market-empty='no-result']") && none.stage.querySelector("[data-market-empty] [data-action='market-install-file']") && none.stage.querySelector("[data-market-empty] [data-market-category='productivity']"), "No results suggests categories, installing from a file and making your own");

  const category = await view("category", zh ? "分类筛选" : "Category filter");
  await click(category.stage.querySelector(".market-toolbar [data-market-category='productivity']"));
  check(category.stage.querySelector(".market-toolbar [data-market-category='productivity']")?.getAttribute("aria-pressed") === "true" && cards(category.stage, "category:productivity").length === 2 && category.stage.querySelector("[data-market-more-all='2']"), "Picking a category in Curated shows vetted plugins in that category and notes hidden ones");
  await click(category.stage.querySelector("[data-action='market-show-all']"));
  check(cards(category.stage, "category:productivity").length === 4 && !cards(category.stage, "category:productivity").includes("@fuyu/page-summary"), "Showing All in a category reveals every plugin whose first category it is");
  await type(category.stage.querySelector<HTMLInputElement>(".market-toolbar input")!, zh ? "效率" : "productivity");
  check(cards(category.stage, "results").includes("@fuyu/page-summary"), "Searching a category name still finds plugins that list it second");

  const withBundles = { snapshot: marketFixture({ bundles: MARKET_BUNDLES }), onReload: () => market.calls.push("view-reload") };
  const bundleCard = (root: ParentNode, id: string) => root.querySelector<HTMLElement>(`[data-market-bundle='${id}']`);
  const member = (root: ParentNode, name: string) => root.querySelector<HTMLElement>(`[data-bundle-member='${name}']`);
  const bundles = await view("bundles", zh ? "套装" : "Bundles", withBundles);
  const bundleSection = bundles.stage.querySelector<HTMLElement>("[data-market-section='bundles']")!;
  check(bundles.stage.querySelector("[data-market-section='updates']")!.compareDocumentPosition(bundleSection) === Node.DOCUMENT_POSITION_FOLLOWING && bundleSection.compareDocumentPosition(bundles.stage.querySelector("[data-market-section='fresh']")!) === Node.DOCUMENT_POSITION_FOLLOWING && cards(bundles.stage, "fresh").length === 6, "Bundles sit between updates and curated plugins, and bundled third-party plugins qualify for Curated");
  check(bundleCard(bundleSection, "starter")?.querySelector("[data-action='bundle-install']")?.textContent === text.bundles.installAll && bundleCard(bundleSection, "starter")?.textContent!.includes(text.bundles.count(3)), "A bundle with nothing installed says how many plugins it has and offers to install them all");
  check(bundleCard(bundleSection, "focus")?.querySelector("[data-action='bundle-install']")?.textContent === text.bundles.installRest(2) && bundleCard(bundleSection, "focus")?.textContent!.includes(text.bundles.owned(1, 4)), "A bundle that is partly installed says how many you have and offers the ones still missing, not counting one this computer cannot run");
  check(!bundleCard(bundleSection, "daily")?.querySelector("[data-action='bundle-install']") && bundleCard(bundleSection, "daily")?.textContent!.includes(text.bundles.done), "A bundle that is all installed has no install button");
  await click(bundleCard(bundleSection, "focus")?.querySelector("[data-action='bundle-install']"));
  const focus = await modal("[data-stage='bundles'] [data-bundle-modal='focus']");
  check(!market.calls.some((call) => call.startsWith("installBundle")) && focus.querySelector("[data-action='confirm-bundle']")?.textContent === text.bundles.confirm(2), "The install button opens a confirmation that says how many plugins it will install, and installs nothing yet");
  check(["@nori/focus-sounds:available", "@lin-dev/pomo-stats:installed", "@ryo/clip-sync:available", "@mio/focus-sync:unavailable"].every((pair) => member(focus, pair.split(":")[0])?.dataset.state === pair.split(":")[1]) && member(focus, "@mio/focus-sync")?.textContent!.includes(text.card.platform) && member(focus, "@lin-dev/pomo-stats")?.textContent!.includes(text.card.installed), "The confirmation lists every plugin in the bundle: which will be installed, which you already have, and which this computer cannot run and why");
  check(focus.querySelector("[data-callout='outside']")?.textContent!.includes("nori") && focus.querySelector("[data-callout='outside']")?.textContent!.includes("ryo") && focus.querySelector("[data-callout='fresh']") && focus.querySelector("[data-bundle-note]")?.textContent!.includes(text.confirm.securityNote) && !/权限|permission/i.test(focus.textContent ?? ""), "It names the publishers outside the Fuyu team, warns about a version still in its waiting period, and says what plugins can do without talking about permissions");
  market.bundleResults.push({ id: "focus", installed: [{ name: "@nori/focus-sounds", version: "1.3.2" }], failed: [{ name: "@ryo/clip-sync", code: "download-failed", message: "fetch failed: ECONNRESET" }] });
  await click(focus.querySelector("[data-action='confirm-bundle']"));
  await waitFor(() => member(focus, "@ryo/clip-sync")?.dataset.state === "failed", "the failed plugin to be marked");
  check(market.calls.includes("installBundle:focus") && market.calls.includes("view-reload") && member(focus, "@nori/focus-sounds")?.dataset.state === "installed" && focus.querySelector("[data-callout='installed']")?.textContent!.includes(text.bundles.installedResult(1)), "Confirming installs the bundle in one request; the plugins that made it are kept and counted");
  check(member(focus, "@ryo/clip-sync")?.querySelector("[role='alert']")?.textContent!.includes("ECONNRESET") && focus.querySelector("[data-action='confirm-bundle']")?.textContent === text.bundles.retry, "The one that failed says why, and the button turns into a retry for what is left");
  market.bundleResults.push({ id: "focus", installed: [{ name: "@ryo/clip-sync", version: "1.1.0" }], failed: [] });
  await click(focus.querySelector("[data-action='confirm-bundle']"));
  await waitFor(() => focus.dataset.bundleAction === "done", "the bundle to finish");
  check(!focus.querySelector("[data-action='confirm-bundle']") && focus.querySelector("[data-action='close-bundle']")?.textContent === text.bundles.close && member(focus, "@mio/focus-sync")?.dataset.state === "unavailable", "After the retry there is nothing left to install and the only button closes the dialog");

  const narrowBundles = await view("bundles-narrow", zh ? "套装（窄窗口）" : "Bundles (narrow window)", withBundles, true);
  await click(bundleCard(narrowBundles.stage, "starter"));
  const starter = await modal("[data-stage='bundles-narrow'] [data-bundle-modal='starter']");
  check(starter.querySelectorAll("[data-bundle-member]").length === 3 && !starter.querySelector("[data-callout='outside']") && [...starter.querySelectorAll<HTMLElement>("[data-bundle-member]")].every((row) => row.scrollWidth <= row.clientWidth), "Clicking the card opens the same confirmation; a bundle of Fuyu's own plugins names no outside publisher, and its rows fit a narrow window");
  const several = await view("bundles-many", zh ? "一次装几个套装" : "Several bundles at once", { ...withBundles, initialBundles: ["starter", "focus", "starter"] }).then(() => modal("[data-stage='bundles-many'] [data-bundle-modal='starter+focus']"));
  check(several.textContent!.includes(text.bundles.titleMany(2)) && several.querySelectorAll("[data-bundle-member]").length === 7 && [...several.querySelectorAll<HTMLElement>("[data-bundle-try]")].map((item) => item.dataset.bundleTry).join() === "@fuyu/rss,@fuyu/page-summary,@fuyu/devices,@nori/focus-sounds,@ryo/clip-sync", "Bundles picked together in the guide open as one confirmation listing every plugin once, with Try on each one still to install");

  const bundleSearch = await view("bundles-search", zh ? "搜索到套装" : "Search finds a bundle", { ...withBundles, initialQuery: zh ? "专注套装" : "deep focus" });
  check(bundleCard(bundleSearch.stage, "focus") && !bundleCard(bundleSearch.stage, "starter") && !bundleSearch.stage.querySelector("[data-market-empty]") && cards(bundleSearch.stage, "results").length === 0, "Searching a bundle's name shows that bundle, even when no single plugin matches");
  await click(bundleSearch.stage.querySelector(".plugin-search__clear"));
  await click(bundleSearch.stage.querySelector(".market-toolbar [data-market-category='productivity']"));
  check(!bundleSearch.stage.querySelector("[data-market-section='bundles']") && cards(bundleSearch.stage, "category:productivity").length === 3, "Picking a category shows only that category's curated plugins, without the bundles");

  const handedBundle = await view("bundles-handed", zh ? "从别处点名一个套装" : "A bundle asked for from elsewhere", { ...withBundles, followRequests: true, initialBundles: ["starter"] });
  check(await modal("[data-stage='bundles-handed'] [data-bundle-modal='starter']"), "The market page can open straight on a bundle's confirmation");
  await act(async () => { requestMarketView({ bundle: "focus" }); });
  check(await modal("[data-stage='bundles-handed'] [data-bundle-modal='focus']") && !handedBundle.stage.querySelector("[data-bundle-modal='starter']") && !market.calls.includes("installBundle:starter"), "A later request switches to the bundle it names; nothing is installed until it is confirmed");
  await handedBundle.unmount();

  const detail = await view("detail", zh ? "插件详情" : "Plugin detail", { initialDetail: "@fuyu/rss" });
  const rss = await waitFor(() => detail.stage.querySelector<HTMLElement>("[data-market-detail-modal='@fuyu/rss'] .market-markdown"), "the RSS readme")
    .then((node) => node.closest<HTMLElement>("[data-market-detail-modal]")!);
  check(rss.querySelector("[data-official]") && rss.querySelector(".plugin-dialog__sub")?.textContent!.startsWith(text.detail.official) && rss.querySelector<HTMLImageElement>(".plugin-dialog__head .plugin-icon__img")?.getAttribute("src") === ICON_SVG, "The detail header has the plugin's icon, the check mark and the Fuyu team as publisher");
  checkDetailLead(rss, text, check);
  check(rss.textContent!.includes(text.detail.likes(212)) && rss.textContent!.includes("MIT") && rss.querySelectorAll(".market-shot").length === 3, "The detail shows likes, license and screenshots");
  check(rss.querySelector("[data-market-link='repository']") && rss.querySelector("[data-action='market-install']"), "and links and an install button");
  check(rss.querySelector("[data-plugin-capabilities] [data-capability='network']") && rss.querySelector("[data-market-commands]") && !rss.querySelector("[data-detail-tab='permissions']"), "The overview lists what the plugin does and its commands, with no permissions tab");
  check(rss.querySelector("[data-capability='reads']")?.textContent!.includes(text.capabilities.abilities.clipboard) && rss.querySelector("[data-capability='controls']")?.textContent!.includes(text.capabilities.abilities.paste), "It says in plain words what the plugin can see and what it can do for you");
  check(!/权限|permission/i.test(rss.textContent ?? ""), "and never talks about permissions");
  await click(rss.querySelector("[data-detail-tab='versions']"));
  check(rss.querySelectorAll("[data-market-version]").length === 3, "The versions tab lists every published version");
  await click(rss.querySelector("[data-detail-tab='readme']"));
  await click(rss.querySelector("[data-shot='1']"));
  const viewer = await waitFor(() => detail.stage.querySelector<HTMLElement>("[data-market-viewer]"), "the screenshot viewer");
  check(viewer.dataset.marketViewer === "1" && viewer.textContent!.includes(text.detail.viewer.position(2, 3)) && viewer.querySelector("img")?.getAttribute("src") === RSS_DETAILS.screenshots[1].url, "Clicking a screenshot opens it large, saying which one of how many");
  await press(viewer, "ArrowRight");
  check(detail.stage.querySelector<HTMLElement>("[data-market-viewer]")?.dataset.marketViewer === "2" && detail.stage.querySelector("[data-market-viewer] [data-viewer-step='next']")?.hasAttribute("disabled"), "Arrow keys step through the screenshots and stop at the last");
  await press(detail.stage.querySelector("[data-market-viewer]")!, "Escape");
  check(!detail.stage.querySelector("[data-market-viewer]") && detail.stage.querySelector("[data-market-detail-modal='@fuyu/rss']"), "Escape closes the large view and leaves the detail open");
  check(!market.calls.includes("try:@fuyu/rss") && !rss.querySelector(".market-try"), "Opening the detail downloads no try package");
  await click(rss.querySelector("[data-market-try-open]"));
  await waitFor(() => rss.querySelector(".market-try[data-market-try='open']"), "the try window opened");
  check(market.calls.includes("try:@fuyu/rss") && !rss.querySelector("iframe"), "「试用」 downloads the try package only on a click and puts no frame in the settings window");
  const tryWindow = ipc.calls.find((call) => call.startsWith("try-window:") && call !== "try-window:close") ?? "";
  check(tryWindow.startsWith(`try-window:${TRY_ID}:dark:`) && tryWindow.length > `try-window:${TRY_ID}:dark:`.length, "It opens the cached package by its hash in the separate try window, dark by default, titled with the plugin");
  await click(rss.querySelector(".market-try .plugin-icon-btn"));
  check(!rss.querySelector(".market-try") && rss.querySelector("[data-market-try-open]")?.getAttribute("aria-pressed") === "false" && ipc.calls.includes("try-window:close"), "Closing the try removes the status and closes the try window");

  const narrowDetail = await view("detail-narrow", zh ? "插件详情（窄窗口）" : "Plugin detail (narrow window)", { initialDetail: "@fuyu/rss" }, true);
  await waitFor(() => narrowDetail.stage.querySelector("[data-market-detail-modal] .market-markdown"), "the narrow readme");

  const confirm = await view("confirm", zh ? "安装确认（第一次信任发布者）" : "Install (first plugin from a publisher)", { initialScope: "all" });
  await click(card(confirm.stage, "@ryo/clip-sync")?.querySelector("[data-action='market-install']"));
  const first = await modal("[data-install-modal='@ryo/clip-sync']");
  check(first.querySelector("[data-callout='first']") && first.querySelector("[data-callout='fresh']") && first.querySelector("[data-install-note]"), "Installing a first plugin from a publisher explains the trust and the waiting period");
  const sees = first.querySelector("[data-capability='reads']")?.textContent ?? "";
  const acts = first.querySelector("[data-capability='controls']")?.textContent ?? "";
  check(sees.includes(text.capabilities.abilities.app) && sees.includes(text.capabilities.abilities.clipboard) && acts.includes(text.capabilities.abilities.paste) && first.querySelector("[data-capability='network']")?.textContent!.includes("relay.clipsync.dev") && first.querySelector("[data-capability='files']"), "and lists in plain words what the plugin can see, what it can do for you, where it connects and that it reads and writes files");
  check(!/权限|permission/i.test(first.textContent ?? ""), "and never talks about permissions");
  check(first.querySelector("[data-action='confirm-install']")?.textContent === text.confirm.confirmTrust, "and the button says you trust the publisher");

  const narrowConfirm = await view("confirm-narrow", zh ? "安装确认（窄窗口）" : "Install (narrow window)", { initialScope: "all" }, true);
  await click(card(narrowConfirm.stage, "@ryo/clip-sync")?.querySelector("[data-action='market-install']"));
  const narrowFirst = await modal("[data-stage='confirm-narrow'] [data-install-modal='@ryo/clip-sync']");
  check([...narrowFirst.querySelectorAll<HTMLElement>("[data-capability]")].every((row) => row.scrollWidth <= row.clientWidth), "In a narrow window the list of abilities wraps instead of running off the side");

  market.details["@fuyu/github-notify"] = { ...RSS_DETAILS, name: "@fuyu/github-notify", installedVersion: "2.0.1", latestVersion: "2.1.0", changelog: "# Changelog\n\n## 2.1.0\n\n- CI 失败的提醒不再重复弹出。\n\n## 2.0.1\n\n- 已经装过的旧说明。\n" };
  const update = await view("update", zh ? "更新确认" : "Update");
  await click(update.stage.querySelector("[data-market-update='@fuyu/github-notify'] [data-action='market-update']"));
  const upd = await modal("[data-install-modal='@fuyu/github-notify']");
  check(upd.dataset.installKind === "update" && upd.textContent!.includes(text.confirm.securityNote) && upd.querySelector("[data-action='confirm-install']")?.textContent === text.confirm.confirmUpdate, "An update asks plainly and says what plugins can do");
  check(upd.querySelector("[data-install-facts] b")?.textContent === text.confirm.versionChange("2.0.1", "2.1.0") && upd.querySelector("[data-install-facts]")?.textContent!.includes("84 KB") && upd.querySelector("[data-install-facts]")?.textContent!.includes("2026-11-17"), "The update shows which version it goes from and to, how big it is and when it was released");
  const notes = await waitFor(() => upd.querySelector<HTMLElement>("[data-update-notes='ready']"), "the release notes");
  check(notes.textContent!.includes("CI 失败的提醒不再重复弹出") && !notes.textContent!.includes("已经装过的旧说明") && !notes.textContent!.includes("Changelog"), "It shows only the changelog entries newer than the installed version");
  check(!upd.querySelector("[data-publisher-avatar]"), "An official plugin's dialog shows no publisher avatar");
  let release = () => undefined as void;
  market.installHold = new Promise<void>((resolve) => { release = resolve; });
  market.installProgress = [{ plugin: "@fuyu/github-notify", version: "2.1.0", step: 1, steps: 1, phase: "download", received: 21_504, total: 86_016 }];
  await click(upd.querySelector("[data-action='confirm-install']"));
  const bar = await waitFor(() => upd.querySelector<HTMLElement>("[data-install-progress='download']"), "the download progress");
  check(bar.textContent!.includes("25%") && bar.textContent!.includes("21 KB") && bar.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow") === "25", "While updating, the dialog shows how much of the package has downloaded");
  market.installProgress = [];
  market.installHold = null;
  release();
  await waitFor(() => !document.querySelector("[data-install-modal='@fuyu/github-notify']"), "the update dialog to close");
  const updatedToast = await waitFor(() => update.stage.querySelector<HTMLElement>("[data-installed-toast='@fuyu/github-notify']"), "the update confirmation toast");
  check(updatedToast.textContent!.includes("2.1.0"), "After updating, a confirmation toast reports the installed version");
  await click(updatedToast.querySelector("[data-action='toast-dismiss']"));
  await waitFor(() => !update.stage.querySelector("[data-installed-toast='@fuyu/github-notify']"), "the update confirmation toast to dismiss");

  const trust = await view("trust", zh ? "更新确认（换了签名密钥）" : "Update (signing key changed)");
  await click(trust.stage.querySelector("[data-market-update='@lin-dev/pomo-stats'] [data-action='market-update']"));
  const key = await modal("[data-install-modal='@lin-dev/pomo-stats']");
  check(key.querySelector("[data-callout='key']") && key.querySelector("[data-action='confirm-install']")?.textContent === text.confirm.confirmKey, "An update signed with a new key says so before anything else");

  const reloads: string[] = [];
  const all = await view("update-all", zh ? "一键更新" : "Update all", { onReload: () => reloads.push("reload") });
  const allButton = all.stage.querySelector<HTMLElement>("[data-market-section='updates'] .plugin-page__heading [data-action='market-update-all']");
  check(allButton?.textContent === text.updateAll.some(1) && all.stage.querySelector("[data-update-all-skipped]")?.textContent === text.updateAll.skipped, "Update all sits on the updates heading, counts only the plugins it can update and says the re-keyed one is left out");
  const before = market.calls.length;
  const dialogs = document.querySelectorAll("[data-install-modal]").length;
  await click(allButton);
  await waitFor(() => reloads.length > 0, "the market to reload after updating");
  const updateCalls = market.calls.slice(before).filter((call) => call.startsWith("install:"));
  check(updateCalls.join(",") === "install:@fuyu/github-notify@2.1.0" && document.querySelectorAll("[data-install-modal]").length === dialogs && !all.stage.querySelector("[data-callout='update-all-failed']"), "Update all installs each plain update at its offered version without a dialog, skips the re-keyed one and reloads the market");

  market.inspected = TOOLBOX_PACKAGE;
  await view("file", zh ? "从 .fuyu 文件安装" : "Install from a .fuyu file", { openedPackage: { seq: 1, fileName: "my-toolbox.fuyu", base64: "AAAA" }, onConsumePackage: () => undefined });
  const local = await modal("[data-install-modal='my-toolbox']");
  market.inspected = null;
  check(local.querySelector("[data-callout='unreviewed'][data-signature-status='missing']") && local.querySelector(`.market-mono[title='${TOOLBOX_PACKAGE.sha256}']`) && local.querySelector("[data-callout='manual']"), "A local file is flagged unreviewed, shows its SHA-256 and says installing turns on manual installs");
  await checkManualSignatureModals({ market, view, modal, text, check });

  requestPluginDetail("@fuyu/weather");
  const manage = await mount("manage", "manage", <PluginsSettingsPage connect={connect} />);
  check(await modal("[data-plugin-detail='@fuyu/weather']"), "Manage opens the plugin's detail on the plugin page");
  await manage.unmount();

  const loading = await view("loading", zh ? "加载中" : "Loading", { host: "connecting", snapshot: null });
  check(loading.stage.querySelector("[data-market-loading]") && loading.stage.querySelector<HTMLInputElement>(".market-toolbar input")?.disabled, "While loading, skeleton cards show and the toolbar is disabled");
  const starting = await view("loading-first", zh ? "第一次下载目录" : "First download", { snapshot: null, refreshing: true }, true); check(starting.stage.querySelector("[data-market-loading]") && starting.stage.textContent!.includes(text.loadingFirst), "The first download says what it is waiting for and that a mirror may take over");
  const cached = await view("neterr", zh ? "网络出错（有缓存）" : "Network error (cached)", { snapshot: marketFixture({ error: "fetch failed: getaddrinfo ENOTFOUND plugins.fuyu.app" }) });
  check(cached.stage.querySelector("[data-market-cached] [data-action='market-retry']") && card(cached.stage, "@fuyu/rss"), "A refresh error keeps the cached list under a warning with a retry");
  await click(cached.stage.querySelector("[data-action='market-retry']"));
  check(market.calls.includes("view-refresh"), "Retry refreshes the index");

  const failed = await view("neterr2", zh ? "网络出错（没缓存）" : "Network error (no cache)", { snapshot: null, failure: "fetch failed: getaddrinfo ENOTFOUND plugins.fuyu.app" });
  check(failed.stage.querySelector("[data-market-empty='error'] [data-action='market-retry']") && failed.stage.querySelector("[data-market-empty='error'] [data-action='market-install-file']"), "With nothing cached, the error offers retry and installing from a file");

  await view("neterr2-narrow", zh ? "网络出错（窄窗口）" : "Network error (narrow window)", { snapshot: null, failure: "fetch failed: getaddrinfo ENOTFOUND plugins.fuyu.app" }, true);
  await view("empty-index", zh ? "索引是空的" : "Empty index", { snapshot: marketFixture({ plugins: [] }) });
  const off = await view("offline", zh ? "插件没开" : "Plugins off", { host: "off", snapshot: null });
  check(off.stage.querySelector("[data-market-empty='offline']"), "With the plugin host off, the market says so");

  ipc.pendingPackage = { fileName: "gadget.fuyu", base64: "AAAA" };
  const redirect = await mount("redirect", "redirect", <PluginsSettingsPage connect={connect} onOpenPage={(page) => opened.push(`plugins:${page}`)} />);
  check(opened.includes("plugins:pluginMarket"), "A .fuyu file sent to the plugin page moves on to the market page");
  await redirect.unmount();

  const live = await mount("live", "live", <><div className="gallery__head"><PluginMarketHeaderActions /></div><PluginMarketPage connect={connect} onOpenPage={(page) => opened.push(`market:${page}`)} /></>);
  const gadget = await modal("[data-install-modal='@me/gadget']");
  check(market.calls.includes("inspect") && gadget.querySelector("[data-callout='manual']"), "and the market page asks to confirm that package");
  await click(gadget.querySelector("[data-action='confirm-install']"));
  await settle(160);
  check(market.calls.includes("manual:true") && market.calls.includes(`installFile:${"b".repeat(64)}`) && !document.querySelector("[data-install-modal='@me/gadget']"), "Confirming a file turns on manual installs and installs exactly the inspected file");

  check(live.stage.querySelector(".gallery__head [data-action='market-install-file']")?.textContent === text.installFromFile, "Install from file lives in the page header");
  await click(live.stage.querySelector("[data-action='market-refresh']"));
  await settle();
  check(market.calls.includes("refresh"), "The header refresh button refreshes the index");

  await type(live.stage.querySelector<HTMLInputElement>(".market-toolbar input")!, "clock");
  check(cards(live.stage, "results").join() === "@someone/clock", "Searching the live market narrows the cards");
  await click(live.stage.querySelector(".plugin-search__clear"));

  await click(live.stage.querySelector("[data-action='market-toggle-installed']"));
  await click(card(live.stage, "@fuyu/weather"));
  const weather = await modal("[data-market-detail-modal='@fuyu/weather']");
  await waitFor(() => weather.querySelector(".market-markdown"), "the weather readme");
  check(!weather.querySelector("[data-market-try-open]"), "A version without a try package shows no 「试用」");
  await press(weather, "Escape");
  check(!document.querySelector("[data-market-detail-modal='@fuyu/weather']"), "Escape closes the detail");
  await click(card(live.stage, "@someone/clock"));
  const clock = await modal("[data-market-detail-modal='@someone/clock']");
  check(Boolean(await waitFor(() => clock.querySelector("[data-market-try-open]"), "the third-party 「试用」")), "A third-party plugin with a try package shows 「试用」 too");
  await press(clock, "Escape");
  await type(live.stage.querySelector<HTMLInputElement>(".market-toolbar input")!, "stocks");
  await click(card(live.stage, "@someone/stocks")?.querySelector("[data-action='market-install']"));
  const stocks = await modal("[data-install-modal='@someone/stocks']");
  await press(stocks, "Escape");
  check(!document.querySelector("[data-install-modal='@someone/stocks']"), "Escape cancels an install");
  await click(card(live.stage, "@someone/stocks")?.querySelector("[data-action='market-install']"));
  await click((await modal("[data-install-modal='@someone/stocks']")).querySelector("[data-action='confirm-install']"));
  await settle(160);
  check(market.calls.includes("install:@someone/stocks@1.0.0") && card(live.stage, "@someone/stocks")?.querySelector("[data-action='market-manage']"), "Confirming installs it and the card switches to Manage");

  await click(live.stage.querySelector(".plugin-search__clear"));
  check(card(live.stage, "@fuyu/weather")?.classList.contains("market-owned__row"), "The installed list stays unfolded after a search");
  await click(card(live.stage, "@fuyu/weather")?.querySelector("[data-action='market-manage']"));
  check(opened.includes("market:pluginsV3"), "Manage goes to the plugin page");
  await live.unmount();
  requestMarketView({ detail: "@fuyu/countdown" });
  const deep = await mount("deep", "deep", <PluginMarketPage connect={connect} />);
  check(await modal("[data-market-detail-modal='@fuyu/countdown']"), "A market request from another page opens straight on that plugin");
  await deep.unmount();
  requestMarketView({ query: "notes" });
  const handed = await mount("handed", "handed", <PluginMarketPage connect={connect} />);
  check(handed.stage.querySelector<HTMLInputElement>(".market-toolbar input")?.value === "notes" && cards(handed.stage, "results").length === 1, "A search handed over from the plugin page is filled in");
  await handed.unmount();
  const side = await mount("settings-search", "settings-search", <><div style={{ width: 212 }}><SettingsSidebar category="general" onCategoryChange={(page) => opened.push(`sidebar:${page}`)} onRowOpen={() => undefined} /></div><PluginMarketPage connect={connect} /></>);
  const sideInput = side.stage.querySelector<HTMLInputElement>(".settings-sidebar__search input")!;
  const marketHits = () => [...side.stage.querySelectorAll<HTMLElement>("[data-market-hits] [data-market-hit]")].map((hit) => hit.dataset.marketHit);
  const sideFinds = (query: string, expected: string) => type(sideInput, query).then(() => waitFor(() => marketHits().join() === expected, `the settings search to offer ${expected} for "${query}"`));
  check(await sideFinds("tianqi", "@fuyu/weather") && side.stage.querySelector(".settings-sidebar__empty") && side.stage.querySelector("[data-market-hits]")?.textContent!.includes(text.settingsSearch.heading), "When no setting matches, the settings search offers the market plugin the words find, by pinyin too");
  check(side.stage.querySelector("[data-market-hit='@fuyu/weather'] .settings-sidebar__hit-tag")?.textContent === text.settingsSearch.installed, "…and says when that plugin is already installed");
  check(await sideFinds(zh ? "便签" : "sticky", "@someone/notes") && !side.stage.querySelector("[data-market-hit] .settings-sidebar__hit-tag"), "A plugin that is not installed is offered without the tag");
  await click(side.stage.querySelector("[data-market-hit='@someone/notes']"));
  check(opened.includes("sidebar:pluginMarket") && await modal("[data-stage='settings-search'] [data-market-detail-modal='@someone/notes']"), "Clicking it goes to the market page and opens that plugin's detail, even when the market page is already showing");
  await side.unmount();
  await checkMarketDependents({ check, click, press, settle, waitFor });
  await checkMarketDiscovery({ browseStage: stage, marketDetails: market.details, opened, view, card, cards, click, type, waitFor, zh, check });
  check(!document.querySelector("[data-installed-toast]"), "No timed install toast remains on the page before snapshot");
  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
