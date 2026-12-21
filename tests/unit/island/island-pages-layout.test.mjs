import assert from "node:assert/strict";
import test from "node:test";
import "./islandPageSlot.mjs";
import { FUYU_PAGE_ID } from "../../../src/desktop/ui/lib/settings/customPanels.ts";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { arrangeIslandPages, customPageName, moveIslandPage, placeIslandPage, readIslandPages, resetIslandPageOrder, setIslandPageHidden, setIslandPageIcon, setIslandPageName, setIslandPagePlacement } from "../../../src/desktop/ui/lib/settings/islandPages.ts";
import * as islandFeatures from "../../../src/desktop/ui/windows/island/features.ts";
const { cycleShortcutPage, headerDotPages, isPageShown, pageForAltDigit, pageShortcutOrder, resolveIslandPage } = islandFeatures;
import { activityPage, resolveHomePage } from "../../../src/desktop/ui/windows/island/homePage.ts";
import { pageSlot } from "../../../src/desktop/ui/windows/island/slots/pageSlot.ts";

const every = { agents: true, todo: true, calendar: true, music: true, clipboard: true, shelf: true, screenshots: true, timer: true, qq: true, wechat: false, qqMail: false, translation: true };
const dots = (features) => headerDotPages(pageSlot.items(), features).map((item) => item.id);

test("a missing or broken fuyu-island-pages keeps today's order", () => {
  for (const raw of [null, "", "{", "[]", JSON.stringify({ version: 2, order: ["timer"] }), JSON.stringify({ version: 1, order: "timer" })]) {
    assert.deepEqual(readIslandPages(raw), { order: [], hidden: [] }, String(raw));
  }
  assert.deepEqual(readIslandPages(JSON.stringify({ version: 1, order: ["timer", 3, "timer", "todo"], hidden: ["music", ""] })), { order: ["timer", "todo"], hidden: ["music"] });
  assert.deepEqual(pageShortcutOrder({ ...every, pageLayout: { order: [], hidden: [] } }), pageShortcutOrder(every));
});

test("a page the saved order has not seen goes right after the page before it in the default order", () => {
  assert.deepEqual(arrangeIslandPages(["a", "b", "c", "d"], ["c", "a"]), ["c", "d", "a", "b"]);
  assert.deepEqual(arrangeIslandPages(["new", "a", "b"], ["b", "a"]), ["new", "b", "a"]);
  assert.deepEqual(arrangeIslandPages(["a", "b"], ["gone-plugin", "b", "a"]), ["gone-plugin", "b", "a"]);
});

test("the header dots, Alt+number and page cycling follow the user's order and skip hidden pages", () => {
  const order = ["timer", "todo", "agents", "music", "calendar", "clipboard", "shelf", "screenshots", "qq", "translation"];
  const pageLayout = { order, hidden: ["music", "qq"] };
  const features = { ...every, pageLayout };
  assert.deepEqual(dots(features), ["timer", "todo", "calendar", "clipboard", "shelf", "screenshots"]);
  assert.deepEqual(pageShortcutOrder(features), ["timer", "todo", "agents", "calendar", "clipboard", "shelf", "screenshots", "translation"]);
  assert.equal(pageForAltDigit(features, 1), "timer");
  assert.equal(pageForAltDigit(features, 3), "agents");
  assert.equal(cycleShortcutPage(features, "translation", 1), "timer");
  assert.equal(isPageShown("music", features), false);
  assert.equal(isPageShown("qq", features), false);
  assert.equal(isPageShown("todo", features), true);
  assert.equal(resolveIslandPage("music", features), "music");
  assert.equal(isPageShown("calendar", { ...features, calendar: false }), false);
  const withPlugin = { ...features, pageLayout: { ...pageLayout, order: order.filter((id) => id !== "agents") } };
  assert.deepEqual(pageShortcutOrder(withPlugin).slice(0, 2), ["agents", "timer"]);
});

test("moving skips pages that are not listed and hiding toggles one id", () => {
  const listed = ["agents", "todo", "music"];
  const layout = { order: ["agents", "plugin-gone", "todo", "music"], hidden: [] };
  assert.deepEqual(moveIslandPage(layout, listed, "todo", -1).order, ["todo", "plugin-gone", "agents", "music"]);
  assert.equal(moveIslandPage(layout, listed, "agents", -1), layout);
  assert.deepEqual(moveIslandPage({ order: [], hidden: [] }, listed, "music", -1).order, ["agents", "music", "todo"]);
  const hidden = setIslandPageHidden(layout, "music", true);
  assert.deepEqual(hidden.hidden, ["music"]);
  assert.deepEqual(setIslandPageHidden(hidden, "music", false).hidden, []);
});

test("dragging a page puts it before another one or at the end", () => {
  const listed = ["agents", "todo", "music", "panel:a"];
  const empty = { order: [], hidden: ["music"] };
  assert.deepEqual(placeIslandPage(empty, listed, "panel:a", "agents"), { order: ["panel:a", "agents", "todo", "music"], hidden: ["music"] });
  assert.deepEqual(placeIslandPage(empty, listed, "agents", null).order, ["todo", "music", "panel:a", "agents"]);
  assert.equal(placeIslandPage(empty, listed, "todo", "todo"), empty);
  assert.equal(placeIslandPage(empty, listed, "todo", "missing"), empty);
});

test("page icons are an optional map that old data does without and junk entries drop out of", () => {
  assert.equal("icons" in readIslandPages(JSON.stringify({ version: 1, order: ["todo"], hidden: [] })), false);
  assert.deepEqual(readIslandPages(JSON.stringify({ version: 1, order: [], hidden: [], icons: { todo: "star", music: 3, "": "cat", calendar: "", timer: "x".repeat(41), "panel:fuyu": "jellyfish" } })),
    { order: [], hidden: [], icons: { todo: "star", "panel:fuyu": "jellyfish" } });
  assert.equal("icons" in readIslandPages(JSON.stringify({ version: 1, order: [], hidden: [], icons: ["star"] })), false);
});

test("setting a page icon keeps order and hidden, and clearing the last one drops the map", () => {
  const layout = { order: ["timer", "todo"], hidden: ["music"] };
  const starred = setIslandPageIcon(layout, "todo", "star");
  assert.deepEqual(starred, { order: ["timer", "todo"], hidden: ["music"], icons: { todo: "star" } });
  assert.deepEqual(setIslandPageIcon(starred, "todo", "cat").icons, { todo: "cat" });
  assert.deepEqual(setIslandPageIcon(starred, "todo", null), layout);
  assert.deepEqual(setIslandPageHidden(starred, "todo", true).icons, { todo: "star" });
  assert.deepEqual(moveIslandPage(starred, ["timer", "todo"], "todo", -1).icons, { todo: "star" });
});

test("page names are optional: old data has none, junk is dropped, blanks unset and long names cut to 16 characters", () => {
  assert.equal("names" in readIslandPages(JSON.stringify({ version: 1, order: ["todo"], hidden: [] })), false);
  assert.equal("names" in readIslandPages(JSON.stringify({ version: 1, order: [], hidden: [], names: ["Work"] })), false);
  const long = "一二三四五六七八九十甲乙丙丁戊己庚辛";
  assert.deepEqual(readIslandPages(JSON.stringify({ version: 1, order: [], hidden: [], names: { todo: "  Work  ", music: 3, calendar: "   ", "": "x", timer: long, "panel:fuyu": "🐟 Home" } })),
    { order: [], hidden: [], names: { todo: "Work", timer: long.slice(0, 16), "panel:fuyu": "🐟 Home" } });
  assert.equal(customPageName(undefined, "todo"), undefined);
  assert.equal(customPageName({ order: [], hidden: [], names: { todo: "Work" } }, "todo"), "Work");
});

test("naming a page keeps every other field, and clearing the last name drops the map", () => {
  const layout = { order: ["timer"], hidden: ["music"], icons: { todo: "star" }, placement: { qq: "left" } };
  const named = setIslandPageName(layout, "panel:fuyu", " Desk ");
  assert.deepEqual(named, { ...layout, names: { "panel:fuyu": "Desk" } });
  assert.deepEqual(setIslandPageName(named, "panel:fuyu", "   "), layout);
  assert.deepEqual(setIslandPageName(named, "panel:fuyu", null), layout);
  assert.deepEqual(setIslandPageIcon(named, "todo", null).names, { "panel:fuyu": "Desk" });
  assert.deepEqual(setIslandPagePlacement(named, "qq", "top").names, { "panel:fuyu": "Desk" });
  assert.deepEqual(resetIslandPageOrder(named), { order: [], hidden: [], icons: { todo: "star" }, names: { "panel:fuyu": "Desk" } });
});

test("resolveHomePage follows the start-page strategy, urgent popups, hidden Fuyu page and side-docked pages", () => {
  const removeFuyu = pageSlot.add({ id: FUYU_PAGE_ID, shortcutOrder: 0, headerDot: true, component: () => null });
  try {
    const home = (strategy, rest = {}) => resolveHomePage({ strategy, urgentPage: null, page: "music", features: every, ...rest });
    assert.equal(home("home"), FUYU_PAGE_ID);
    assert.equal(home("last"), "music");
    assert.equal(home("last", { urgentPage: "agents" }), "agents");
    assert.equal(home("last", { urgentPage: "agents", features: { ...every, agents: false } }), "music");
    assert.equal(home("last", { features: { ...every, music: false } }), FUYU_PAGE_ID);
    const hiddenMusic = { ...every, pageLayout: { order: [], hidden: ["music"] } };
    assert.equal(home("last", { features: hiddenMusic }), FUYU_PAGE_ID);
    const sideDockedMusic = {
      ...every,
      pageLayout: { order: [], hidden: [], placement: { music: "left" } },
      enabledSides: { left: true, right: false },
    };
    assert.equal(home("last", { features: sideDockedMusic }), FUYU_PAGE_ID);
    const hiddenFuyu = { ...every, pageLayout: { order: ["timer", "todo", "agents"], hidden: [FUYU_PAGE_ID] } };
    assert.equal(home("home", { features: hiddenFuyu }), "timer");
    assert.equal(home("last", { features: hiddenFuyu }), "music");

    assert.equal(home("fixed", { fixedPage: "calendar" }), "calendar");
    assert.equal(home("fixed", { fixedPage: "calendar", urgentPage: "agents" }), "agents");
    assert.equal(home("fixed", { fixedPage: "" }), FUYU_PAGE_ID);
    assert.equal(home("fixed", { fixedPage: "music", features: hiddenMusic }), FUYU_PAGE_ID);
    assert.equal(home("fixed", { fixedPage: "calendar", page: "timer", features: { ...every, calendar: false } }), FUYU_PAGE_ID);
    assert.equal(home("home", { fixedPage: "calendar" }), FUYU_PAGE_ID);

    assert.equal(home("active", { activePage: "agents" }), "agents");
    assert.equal(home("active", { activePage: null }), FUYU_PAGE_ID);
    assert.equal(home("active", { activePage: "agents", urgentPage: "qq" }), "qq");
    assert.equal(home("last", { activePage: "agents" }), "music");
  } finally {
    removeFuyu();
  }
});

test("activityPage takes the collapsed bar's top page, then a live hover card, and skips pages that are not shown", () => {
  const agentLine = { page: "agents" };
  const lyricLine = { page: "music" };
  const reservedLyric = { page: "music", reserve: true };
  const todoLine = {};
  const unread = { category: "unread", page: "qq" };
  const todoCard = { category: "todo", page: "todo" };
  assert.equal(activityPage([agentLine, lyricLine], [unread], every), "agents");
  assert.equal(activityPage([todoLine, lyricLine], [unread], every), "music");
  assert.equal(activityPage([reservedLyric], [unread], every), "qq");
  assert.equal(activityPage([agentLine], [unread], { ...every, agents: false }), "qq");
  assert.equal(activityPage([], [todoCard], every), null);
  assert.equal(activityPage([], [unread], { ...every, qq: false }), null);
  assert.equal(activityPage([], [], every), null);
});

test("activityPage ignores the built-in Agent idle popup and only takes plugin page requests", () => {
  const agentIdle = new Map([["agents", { page: "agents", open: false, urgent: false }]]);
  assert.equal(activityPage([], [], every, agentIdle), null);
  const withRequest = new Map([...agentIdle, ["qq", { page: "qq", open: false, urgent: false, request: true }]]);
  assert.equal(activityPage([], [], every, withRequest), "qq");
  const urgentRequest = new Map([["qq", { page: "qq", open: true, urgent: true, request: true }]]);
  assert.equal(activityPage([], [], every, urgentRequest), null);
});

test("expandStartPage defaults to last and migrates the old rememberLastPage switch", () => {
  assert.equal(DEFAULT_SETTINGS.islandExpandShortcut, "");
  assert.equal(normalizeSettings({}).islandExpandShortcut, "");
  assert.equal(normalizeSettings({ islandExpandShortcut: 42 }).islandExpandShortcut, "");
  assert.equal(normalizeSettings({ islandExpandShortcut: " Ctrl+Alt+Space " }).islandExpandShortcut, "Ctrl+Alt+Space");
  assert.equal(DEFAULT_SETTINGS.expandStartPage, "last");
  assert.equal(DEFAULT_SETTINGS.expandStartPageId, "");
  assert.equal(DEFAULT_SETTINGS.rememberLastPage, true);
  assert.equal(normalizeSettings({}).expandStartPage, "last");
  assert.equal(normalizeSettings({ rememberLastPage: "yes" }).expandStartPage, "last");
  assert.equal(normalizeSettings({ rememberLastPage: false }).expandStartPage, "home");
  assert.equal(normalizeSettings({ rememberLastPage: false }).rememberLastPage, false);
  assert.equal(normalizeSettings({ rememberLastPage: true }).expandStartPage, "last");
  assert.equal(normalizeSettings({ rememberLastPage: true, expandStartPage: "active" }).expandStartPage, "active");
  assert.equal(normalizeSettings({ rememberLastPage: true, expandStartPage: "active" }).rememberLastPage, false);
  assert.equal(normalizeSettings({ expandStartPage: "last" }).rememberLastPage, true);
  assert.equal(normalizeSettings({ expandStartPage: "sideways", rememberLastPage: false }).expandStartPage, "home");
  assert.equal(normalizeSettings({ expandStartPage: "sideways", rememberLastPage: true }).expandStartPage, "last");
  assert.equal(normalizeSettings({ expandStartPage: "sideways" }).expandStartPage, "last");
  assert.equal(normalizeSettings({ expandStartPage: "fixed", expandStartPageId: " calendar " }).expandStartPageId, "calendar");
  assert.equal(normalizeSettings({ expandStartPageId: 3 }).expandStartPageId, "");
});

test("headerDotPages stays an order-preserving subsequence of pageShortcutOrder when unseen pages anchor to disabled pages", () => {
  const savedWithDisabledAnchor = {
    ...every,
    music: false,
    clipboard: false,
    shelf: false,
    screenshots: false,
    pageLayout: { order: ["timer", "music", "todo", "agents"], hidden: [] },
  };
  assert.deepEqual(pageShortcutOrder(savedWithDisabledAnchor), ["timer", "qq", "translation", "calendar", "todo", "agents"]);
  assert.deepEqual(dots(savedWithDisabledAnchor), ["timer", "calendar", "todo"]);

  const removeBattery = pageSlot.registry.add(pageSlot.name, { id: "battery", component: () => null }, "@fuyu/battery", { external: true });
  try {
    const withUnseenPlugin = {
      ...every,
      music: false,
      calendar: false,
      clipboard: false,
      shelf: false,
      screenshots: false,
      timer: false,
      pageLayout: { order: ["timer", "todo", "agents"], hidden: [] },
    };
    assert.deepEqual(pageShortcutOrder(withUnseenPlugin), ["battery", "qq", "translation", "todo", "agents"]);
    assert.deepEqual(dots(withUnseenPlugin), ["battery", "todo"]);
  } finally {
    removeBattery();
  }
});

test("headerPageOrder follows the visual left-to-right header layout with qq and translation honoring pageLayout.order", () => {
  assert.equal(typeof islandFeatures.headerPageOrder, "function");
  const removeFuyu = pageSlot.add({ id: FUYU_PAGE_ID, shortcutOrder: 0, headerDot: true, component: () => null });
  const removeBattery = pageSlot.registry.add(pageSlot.name, { id: "battery", component: () => null }, "@fuyu/battery", { external: true });
  const removeWeather = pageSlot.registry.add(pageSlot.name, { id: "weather", component: () => null }, "@fuyu/weather", { external: true });
  const removeQuiet = pageSlot.registry.add(pageSlot.name, { id: "quiet", headerDot: false, component: () => null }, "@fuyu/quiet", { external: true });
  try {
    const features = {
      ...every,
      music: false,
      clipboard: false,
      screenshots: false,
      timer: false,
      pageLayout: {
        order: [FUYU_PAGE_ID, "todo", "agents", "translation", "qq", "battery", "music", "shelf", "screenshots", "timer", "weather", "calendar"],
        hidden: [],
      },
    };
    assert.deepEqual(
      islandFeatures.headerPageOrder(features),
      [FUYU_PAGE_ID, "todo", "agents", "translation", "qq", "battery", "shelf", "weather", "calendar"],
    );
    assert.deepEqual(
      islandFeatures.headerPageOrder(features, false),
      [FUYU_PAGE_ID, "todo", "agents", "qq", "battery", "shelf", "weather", "calendar"],
    );
    const messagesAndTranslationBeforeAgents = {
      ...features,
      pageLayout: {
        order: ["qq", FUYU_PAGE_ID, "todo", "battery", "shelf", "weather", "calendar", "translation", "agents"],
        hidden: [],
      },
    };
    assert.deepEqual(
      islandFeatures.headerPageOrder(messagesAndTranslationBeforeAgents),
      ["qq", FUYU_PAGE_ID, "todo", "battery", "shelf", "weather", "calendar", "translation", "agents"],
    );
    const hiddenRightAndAgents = {
      ...features,
      pageLayout: { ...features.pageLayout, hidden: ["agents", "qq"] },
    };
    assert.deepEqual(
      islandFeatures.headerPageOrder(hiddenRightAndAgents),
      [FUYU_PAGE_ID, "todo", "translation", "battery", "shelf", "weather", "calendar"],
    );
    const sideDocked = {
      ...features,
      pageLayout: { ...features.pageLayout, placement: { qq: "left", translation: "right" } },
      enabledSides: { left: true, right: true },
    };
    assert.deepEqual(
      islandFeatures.headerPageOrder(sideDocked),
      [FUYU_PAGE_ID, "todo", "agents", "battery", "shelf", "weather", "calendar"],
    );
  } finally {
    removeQuiet();
    removeWeather();
    removeBattery();
    removeFuyu();
  }
});
