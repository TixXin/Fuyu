import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { SettingsSidebar } from "../../../src/desktop/ui/windows/settings/SettingsSidebar";
import type { SettingsWhatsNewView } from "../../../src/desktop/ui/windows/settings/useSettingsWhatsNew";
import "../../../src/desktop/ui/windows/settings/slots/categories";
import { FEATURE_PAGES, settingsCategoryFor, type SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";

const savedLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
window.addEventListener("beforeunload", () => {
  if (savedLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
  else localStorage.setItem(LOCALE_STORAGE_KEY, savedLocale);
});
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

let opened: SettingsCategory[] = [];
function Sidebar({ start, hidden, whatsNew }: { start: SettingsCategory; hidden?: ReadonlySet<SettingsCategory>; whatsNew?: SettingsWhatsNewView }) {
  const [category, setCategory] = useState<SettingsCategory>(start);
  return (
    <SettingsSidebar
      category={category}
      hidden={hidden}
      whatsNew={whatsNew}
      onCategoryChange={(next) => {
        opened.push(next);
        setCategory(next);
      }}
    />
  );
}

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const host = document.getElementById("sidebar")!;
const root = createRoot(host);
let mounts = 0;
const mount = (start: SettingsCategory, hidden?: ReadonlySet<SettingsCategory>, whatsNew?: SettingsWhatsNewView) =>
  act(async () => {
    root.render(<StrictMode><I18nProvider><Sidebar key={++mounts} start={start} hidden={hidden} whatsNew={whatsNew} /></I18nProvider></StrictMode>);
  });
const element = <T extends Element = HTMLElement>(selector: string) => {
  const found = host.querySelector<T>(selector);
  if (!found) throw new Error(`Missing ${selector}`);
  return found;
};
const listed = () => [...host.querySelectorAll<HTMLElement>(".settings-sidebar__item[data-category]")].map((item) => item.dataset.category!);
const search = () => element<HTMLInputElement>(".settings-sidebar__search input");
const type = async (value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setter.call(search(), value); search().dispatchEvent(new Event("input", { bubbles: true })); });
};
const press = (key: string) => act(async () => { search().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });

try {
  await mount(settingsCategoryFor(new URLSearchParams(location.search).get("page") ?? "") ?? "general");
  if (new URLSearchParams(location.search).has("page")) throw "manual";

  const groupRows = () => [...host.querySelectorAll<HTMLButtonElement>(".settings-sidebar__folder")];
  const group = (name: string) => element<HTMLButtonElement>(`.settings-sidebar__folder[data-group='${name}']`);
  check(groupRows().map((row) => row.dataset.group).join() === "basics,features,agents,extensions"
    && groupRows().every((row) => row.getAttribute("aria-expanded") === "true"),
    "Every group is a row that folds, and all start unfolded");
  check(listed().join() === "overview,general,appearance,islandLayout,sideDocks,behavior,shortcuts,todos,calendar,music,translation,clipboard,shelf,screenshot,voiceInput,behaviorAlerts,messages,aiServices,agents,agentAppearance,agentAlerts,agentRemote,pluginsV3,pluginSettings,pluginMarket,pluginDiagnostics,actions,generalApi,about",
    "Every sidebar item is listed at first: the overview on top, Appearance and the island layout, AI services leading the AI Agent group, the four AI Agent items in their groups, and Plugins, Plugin settings, the plugin market, Plugin monitor and the local API in Extensions");
  check(host.querySelector(".settings-sidebar__footer [data-category='about']"), "About is pinned below the page list");
  check(element(".settings-sidebar__item--active").dataset.category === "general", "The open page is marked");

  await act(async () => { group("features").click(); });
  check(group("features").getAttribute("aria-expanded") === "false" && !listed().includes("todos") && listed().includes("agents"),
    "Folding Features hides only its pages");
  await act(async () => { group("basics").click(); });
  check(listed().filter((item) => ["general", "behavior", "appearance", "theme", "shortcuts"].includes(item)).join() === "general",
    "A folded group keeps the open page listed");
  check(group("basics").getAttribute("aria-label") === "展开「基础」", "The row says what clicking it does");

  await type("蓝牙");
  check(listed().join() === "behaviorAlerts", "Searching a keyword lists only the pages that have it");
  await type("剪贴");
  check(listed().join() === "clipboard" && group("features").disabled, "Search also finds pages in folded groups");
  await press("Enter");
  check(opened[opened.length - 1] === "clipboard" && element(".settings-sidebar__item--active").dataset.category === "clipboard",
    "Enter opens the first match");
  await type("不存在的设置");
  check(listed().length === 0 && host.querySelector(".settings-sidebar__empty"), "A search with no match says so");
  await press("Escape");
  check(search().value === "" && group("features").getAttribute("aria-expanded") === "false", "Escape clears the search; folded groups stay folded");
  await act(async () => { group("features").click(); });
  await act(async () => { group("basics").click(); });
  check(listed().length === 29, "Unfolding shows the pages again");
  check(!host.querySelector(".settings-sidebar__more"), "With every feature on there is no link to turn more on");

  host.style.height = "600px";
  await mount("overview");
  const list = element(".settings-sidebar__list");
  const shownAt = (page: string) => {
    const box = element(`.settings-sidebar__item[data-category='${page}']`).getBoundingClientRect();
    return box.bottom <= list.getBoundingClientRect().bottom;
  };
  check(group("features").getAttribute("aria-expanded") === "false" && group("extensions").getAttribute("aria-expanded") === "true"
    && list.scrollHeight <= list.clientHeight && shownAt("actions") && shownAt("generalApi"),
    "When the list does not fit, the biggest group folds first so Extensions and Actions show without scrolling");
  await mount("todos");
  check(group("features").getAttribute("aria-expanded") === "true" && listed().includes("todos") && listed().includes("calendar"),
    "The group holding the open page never folds by itself");
  host.removeAttribute("style");

  const off = new Set<SettingsCategory>([...FEATURE_PAGES.music, ...FEATURE_PAGES.agents]);
  await mount("general", off);
  check(!listed().includes("music") && !listed().some((page) => FEATURE_PAGES.agents.includes(page as SettingsCategory)) && listed().includes("todos"),
    "Pages of features that are off are left out");
  check(!listed().includes("agents"), "AI Agent is left out when agents are off");
  await act(async () => { element<HTMLButtonElement>(".settings-sidebar__more").click(); });
  check(opened[opened.length - 1] === "overview", "The link under Features opens the overview, where features are turned on");
  await mount("music", off);
  check(listed().includes("music") && element(".settings-sidebar__item--active").dataset.category === "music", "The open page stays listed even when its feature is off");
  await type("岛上显示");
  check(listed().join() === "music,agentAppearance", "Search still finds the pages of features that are off");
  let dismissed = 0;
  await mount("overview", undefined, {
    unreadPages: new Set<SettingsCategory>(["general", "behaviorTuck"]),
    unreadCount: 2,
    searchSince: new Set(["0.3.14"]),
    searchPages: new Set(["general", "behaviorTuck"]),
    onDismissAll: () => { dismissed += 1; },
  });
  check(
    element(".settings-sidebar__whats-new-open").textContent?.includes("本版新增")
      && element(".settings-sidebar__whats-new-count").textContent === "2",
    "What's new bar shows the unread count in the sidebar",
  );
  const generalBadge = element(".settings-sidebar__item[data-category='general'] .settings-sidebar__new");
  const generalBadgeBox = generalBadge.getBoundingClientRect();
  check(
    generalBadge.textContent === "NEW"
      && Math.round(generalBadgeBox.height) === 16 && generalBadgeBox.width < 48
      && element(".settings-sidebar__item[data-category='behavior'] .settings-sidebar__new").textContent === "NEW",
    "Unread pages and tabs bubble compact NEW badges onto their sidebar items",
  );
  await act(async () => { group("basics").click(); });
  const folderBadge = group("basics").querySelector<HTMLElement>(".settings-sidebar__new");
  const folderBadgeBox = folderBadge?.getBoundingClientRect();
  check(
    folderBadge?.textContent === "NEW" && Boolean(folderBadgeBox) && Math.round(folderBadgeBox!.height) === 16 && folderBadgeBox!.width < 48,
    "Collapsing a group with unread pages bubbles a compact NEW badge onto the group header",
  );
  await act(async () => { element<HTMLButtonElement>(".settings-sidebar__whats-new-open").click(); });
  check(search().value === "本版新增", "Clicking the What's new bar filters settings by the new query");
  await act(async () => { element<HTMLButtonElement>(".settings-sidebar__whats-new-dismiss").click(); });
  check(dismissed === 1, "Clicking mark all as read invokes the dismiss handler");

  await mount("sounds");
  check(element(".settings-sidebar__item--active").dataset.category === "agentAlerts", "A tab marks the sidebar item it belongs to");
  await type("音效");
  check(listed().join() === "agentAlerts" && host.querySelector(".settings-sidebar__hit--tab[data-tab='sounds']"), "A tab found by search shows under its sidebar item");
  await act(async () => { element<HTMLButtonElement>(".settings-sidebar__hit--tab[data-tab='sounds']").click(); });
  check(opened[opened.length - 1] === "sounds", "…and opens that tab");
  await press("Escape");
  await act(async () => { element<HTMLButtonElement>(".settings-sidebar__item[data-category='appearance']").click(); });
  check(opened[opened.length - 1] === "theme", "Appearance opens on its first tab, Style");

  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  if (error !== "manual") {
    document.documentElement.dataset.testResult = "failed";
    messages.push(`FAIL ${String(error)}`);
    console.error(error);
  }
} finally {
  document.getElementById("results")!.textContent = messages.join("\n");
}
