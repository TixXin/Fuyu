import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import test from "node:test";
import "./settingsCategorySlot.mjs";
import { DEFAULT_SETTINGS_CATEGORY, FEATURE_PAGES, featureLead, entryOf, entryPages, isCategoryAvailable, pagesOfFeaturesOff, searchCategories, settingsCategories, settingsCategoryFor, settingsGroups, sidebarItemOf, pagesUnderTab, parentOf, subPagesOf, tabLeadOf } from "../../../src/desktop/ui/windows/settings/categories.ts";
import { categorySlot } from "../../../src/desktop/ui/windows/settings/slots/categorySlot.ts";
import { keyText, shortcutLabel } from "../../../src/desktop/ui/lib/shortcut/shortcut.ts";
import { isTitleHit, isWhatsNewQuery, looserQueries, normalizeSearchText, pageScore, searchSettingsRows, searchWords, visibleSearchEntries } from "../../../src/desktop/ui/windows/settings/settingsSearch.ts";
import { zhCN as CATEGORY_TEXT } from "../../../src/desktop/ui/i18n/sections/settings/categories.ts";
import { ROW_NEEDS } from "../../../src/desktop/ui/windows/settings/searchNeeds.ts";
import { en as enSettings, zhCN as zhSettings } from "../../../src/desktop/ui/i18n/sections/settings/index.ts";
import { applyAutoSince, buildWhatsNewIndex, latestReleaseTag, mergePlatforms, mergeStates, pairLocales } from "../../../scripts/build/settings-search-index.mjs";

const SETTINGS_CATEGORIES = settingsCategories();
const SETTINGS_GROUPS = settingsGroups();
const LOCALES = ["zh-CN", "en"];
const row = (page, zh, en) => ({ page, "zh-CN": zh, en });
const ENTRIES = [
  row("agents", { group: "会话列表", title: "隐藏已退出的会话", description: "按进程是否还在判断" }, { group: "Session list", title: "Hide sessions that have quit", description: "Told by whether the process is alive" }),
  row("agents", { group: "会话卡片", title: "会话来源", options: ["只显示图标", "图标和名称"] }, { group: "Session cards", title: "Session source", options: ["Icon only", "Icon and name"] }),
  row("agentAlerts", { group: "弹出提醒", title: "会话完成时" }, { group: "Pop-up alerts", title: "When a session finishes" }),
];
const PAGES = { agents: "会话 AI Agent", agentAlerts: "弹出提醒 AI Agent 弹出 提醒" };
const search = (query, locale = "zh-CN") => searchSettingsRows(query, ENTRIES, locale, LOCALES, (page) => PAGES[page]);

test("search text ignores case, width, spaces and punctuation", () => {
  assert.equal(normalizeSearchText(" Auto-Tuck　ＡＢ 弹出 提醒。"), "autotuckab弹出提醒");
  assert.deepEqual(searchWords("  弹出 提醒 "), ["弹出", "提醒"]);
});

test("a title beats a choice, which beats a description", () => {
  assert.deepEqual(search("会话").map((hit) => hit.text.title), ["隐藏已退出的会话", "会话来源", "会话完成时"]);
  assert.deepEqual(search("图标").map((hit) => hit.text.title), ["会话来源"]);
  assert.deepEqual(search("进程").map((hit) => hit.text.title), ["隐藏已退出的会话"]);
  assert.ok(search("会话来源")[0].score > search("图标")[0].score);
});

test("any language finds a row, shown in the language asked for", () => {
  assert.deepEqual(search("hide sessions").map((hit) => hit.text.title), ["隐藏已退出的会话"]);
  assert.deepEqual(search("隐藏", "en").map((hit) => hit.text.title), ["Hide sessions that have quit"]);
});

test("every word must match; the page's own text helps but cannot stand alone", () => {
  assert.deepEqual(search("弹出 完成").map((hit) => hit.page), ["agentAlerts"]);
  assert.deepEqual(search("弹出"), [], "a page's name alone lists no rows");
  assert.deepEqual(search("会话 不存在"), []);
});

test("Enter opens a row only when the query is in its title", () => {
  assert.ok(isTitleHit(search("会话来源")[0], "会话来源"));
  assert.ok(!isTitleHit(search("进程")[0], "进程"));
  assert.ok(!isTitleHit(undefined, "x"));
});

test("pages match words written together or apart", () => {
  const describe = (page) => (page === "agentAlerts" ? "弹出提醒 AI Agent 弹出 提醒 通知" : "");
  assert.ok(searchCategories("弹出提醒", describe).includes("agentAlerts"));
  assert.ok(searchCategories("弹出 通知", describe).includes("agentAlerts"));
});

test("the index keeps each row once and pairs the languages row by row", () => {
  const on = [{ page: "agents", group: "g", title: "a", since: "0.3.14" }, { page: "agents", group: "g", title: "b" }];
  const defaults = [{ page: "agents", group: "g", title: "a" }, { page: "agents", group: "g", title: "c" }];
  const merged = mergeStates([on, defaults]);
  assert.deepEqual(merged.map((entry) => entry.title), ["a", "b", "c"]);
  assert.equal(merged[0].since, "0.3.14");
  const paired = pairLocales({
    "zh-CN": [{ page: "agents", group: "组", title: "甲", since: "0.3.14" }, { page: "agents", group: "组", title: "乙" }],
    en: [{ page: "agents", group: "G", title: "A", since: "0.3.14" }, { page: "agents", group: "G", title: "B" }],
  });
  assert.deepEqual(paired, [
    { page: "agents", since: "0.3.14", "zh-CN": { group: "组", title: "甲" }, en: { group: "G", title: "A" } },
    { page: "agents", "zh-CN": { group: "组", title: "乙" }, en: { group: "G", title: "B" } },
  ]);
  assert.deepEqual(buildWhatsNewIndex(paired), [
    { page: "agents", since: "0.3.14", "zh-CN": { group: "组", title: "甲" }, en: { group: "G", title: "A" } },
  ]);
  assert.throws(() => pairLocales({ "zh-CN": [{ page: "agents", group: "", title: "x" }], en: [] }));
  assert.throws(() => pairLocales({ "zh-CN": [{ page: "agents", group: "", title: "x" }], en: [{ page: "about", group: "", title: "x" }] }));
  assert.throws(() => pairLocales({ "zh-CN": [{ page: "agents", group: "", title: "x", since: "0.3.14" }], en: [{ page: "agents", group: "", title: "x" }] }));
});

test("searching new or 本版新增 surfaces active since entries on top", () => {
  assert.ok(isWhatsNewQuery("new") && isWhatsNewQuery("本版新增") && isWhatsNewQuery("新功能") && !isWhatsNewQuery("外观"));
  const withSince = [
    { ...ENTRIES[0], since: "0.3.14" },
    ENTRIES[1],
    { ...ENTRIES[2], since: "0.3.12" },
  ];
  const hits = searchSettingsRows("new", withSince, "zh-CN", LOCALES, (page) => PAGES[page], new Set(["0.3.14"]));
  assert.deepEqual(hits.map((hit) => [hit.text.title, hit.isNew]), [["隐藏已退出的会话", true]]);
  assert.ok(isTitleHit(hits[0], "new"));
  assert.deepEqual(searchSettingsRows("new", withSince, "zh-CN", LOCALES, (page) => PAGES[page], new Set(["0.3.14"]), new Set(["agentAlerts"])), []);
  assert.deepEqual(searchSettingsRows("本版新增", withSince, "zh-CN", LOCALES, (page) => PAGES[page], new Set()), []);
});

test("a page whose feature the system lacks is not offered", () => {
  const mac = new Set(["clipboard", "music", "qq"]);
  assert.equal(isCategoryAvailable("clipboard", mac), false);
  assert.equal(isCategoryAvailable("music", mac), false);
  assert.equal(isCategoryAvailable("messages", mac), true);
  assert.equal(isCategoryAvailable("general", mac), true);
  assert.equal(isCategoryAvailable("clipboard", new Set()), true);
});

test("on a Mac a shortcut reads with the modifier symbols in Apple's order", () => {
  assert.equal(shortcutLabel("Shift+Win+V", true), "⇧⌘V");
  assert.equal(shortcutLabel("Ctrl+Alt+Shift+Win+F5", true), "⌃⌥⇧⌘F5");
  assert.equal(shortcutLabel("Ctrl+Shift+W", false), "Ctrl+Shift+W");
  assert.equal(keyText("Alt+数字，Ctrl+K", true), "⌥数字，⌘K");
  assert.equal(keyText("Alt+数字", false), "Alt+数字");
});

test("the settings window opens on the overview, and a feature that is off takes its pages out of the menu", () => {
  assert.equal(DEFAULT_SETTINGS_CATEGORY, "overview");
  const allOn = Object.fromEntries(Object.keys(FEATURE_PAGES).map((feature) => [feature, true]));
  assert.equal(pagesOfFeaturesOff(allOn).size, 0);
  const off = pagesOfFeaturesOff({ ...allOn, agents: false, music: false });
  assert.deepEqual([...off].sort(), [...FEATURE_PAGES.agents, ...FEATURE_PAGES.music].sort());
  assert.ok(!off.has("overview") && !off.has("messages") && !off.has("noticeCenter") && !off.has("general"));
  for (const pages of Object.values(FEATURE_PAGES)) for (const page of pages) assert.ok(SETTINGS_CATEGORIES.includes(page), page);
});

test("the sidebar lists 18 entries in at most 3 groups, and every page is reachable from one of them", () => {
  assert.deepEqual(SETTINGS_GROUPS.map((group) => [group.label, group.categories]), [
    [null, ["overview"]],
    ["basics", ["general", "islandLayout", "noticeCenter", "shortcuts"]],
    ["features", ["todos", "calendar", "messagesIm", "timer", "music", "clipboard", "screenshot", "translation", "shelf"]],
    ["extensions", ["aiServices", "agents", "pluginsV3"]],
    [null, ["about"]],
  ]);
  const listed = SETTINGS_GROUPS.flatMap((group) => group.categories);
  const reachable = new Set(listed.flatMap((item) => [item, ...entryPages(item)].flatMap((page) => [page, ...subPagesOf(page)])));
  assert.deepEqual([...reachable].sort(), [...SETTINGS_CATEGORIES].sort());
});

test("a feature card opens the page the sidebar lists, not its reminders", () => {
  assert.equal(featureLead("todos"), "todos");
  assert.equal(featureLead("calendar"), "calendar");
  assert.equal(featureLead("agents"), "agents");
  assert.equal(featureLead("music"), "music");
});

test("an entry shows at most 5 tabs; pages that belong together share one", () => {
  for (const item of SETTINGS_GROUPS.flatMap((group) => group.categories)) {
    const tabs = new Set(entryPages(item).map(tabLeadOf));
    assert.ok(tabs.size <= 5, `${item}: ${[...tabs].join(", ")}`);
  }
  assert.deepEqual(pagesUnderTab("theme"), ["theme", "themeStyle"]);
  assert.deepEqual(pagesUnderTab("behavior"), ["behavior", "behaviorMotion", "behaviorTuck", "behaviorPower"]);
  assert.equal(tabLeadOf("islandPanel"), "islandLayout");
});

test("reminders from every feature open under the notification center, and old page names still work", () => {
  for (const page of ["agentAlerts", "messages", "todosReminders", "calendarAlerts", "timerAlerts", "behaviorAlerts", "sounds", "agentPush"]) assert.equal(sidebarItemOf(page), "noticeCenter", page);
  assert.equal(sidebarItemOf("agentRings"), "agents");
  assert.equal(sidebarItemOf("generalApi"), "general");
  assert.equal(sidebarItemOf("actions"), "pluginsV3");
  assert.equal(sidebarItemOf("islandLayout"), sidebarItemOf("theme"));
  assert.equal(settingsCategoryFor("appearanceCollapsed"), "islandLayout");
  assert.equal(settingsCategoryFor("themeMarket"), "theme");
  assert.equal(settingsCategoryFor("sync"), "generalSync");
  assert.equal(settingsCategoryFor("behaviorQuiet"), "behaviorPower");
});

test("everyday words find a setting, and a short English word matches whole words only", () => {
  const rows = [
    row("theme", { group: "浅色和深色", title: "深浅色", options: ["浅色", "深色"] }, { group: "Light and dark", title: "Appearance", options: ["Light", "Dark"] }),
    row("general", { group: "网络", title: "GitHub 加速" }, { group: "Network", title: "GitHub mirrors", description: "Uses the first available mirror, checked daily" }),
    row("aiServices", { group: "AI 服务", title: "模型" }, { group: "AI services", title: "AI model" }),
  ];
  const pages = (query) => searchSettingsRows(query, rows, "zh-CN", LOCALES, () => "").map((hit) => hit.page);
  const pause = [row("noticeCenter", { group: "", title: "暂停提醒" }, { group: "", title: "Pause alerts" })];
  for (const query of ["关闭提醒", "免打扰", "老是弹出来", "mute"]) assert.equal(searchSettingsRows(query, pause, "zh-CN", LOCALES, () => "").length, 1, query);
  assert.deepEqual(pages("夜间模式"), ["theme"]);
  assert.deepEqual(pages("night mode"), ["theme"]);
  assert.deepEqual(pages("怎么换深色"), []);
  assert.deepEqual(pages("深色在哪里"), ["theme"]);
  assert.deepEqual(pages("AI"), ["aiServices"], "not a(vai)lable or d(ai)ly");
  const describe = (page) => `${CATEGORY_TEXT[page] ?? ""} ${CATEGORY_TEXT.keywords[page] ?? ""}`;
  assert.ok(searchCategories("关闭通知", describe).includes("noticeCenter"));
  assert.ok(searchCategories("客服", describe).includes("aboutHelp"));
  assert.ok(searchCategories("换肤", describe).includes("theme"));
});

test("a sub-page stays out of the sidebar, lights up its parent and is listed under it for search", () => {
  const remove = categorySlot.add({ id: "demoDetails", parent: "about", component: () => null }, "demo");
  try {
    assert.ok(settingsCategories().includes("demoDetails"));
    assert.ok(!settingsGroups().flatMap((group) => group.categories).includes("demoDetails"));
    assert.equal(parentOf("demoDetails"), "about");
    assert.equal(parentOf("about"), null);
    assert.equal(sidebarItemOf("demoDetails"), "about");
    assert.deepEqual(subPagesOf("about"), ["demoDetails"]);
    assert.equal(entryOf("demoDetails"), null);
  } finally {
    remove();
  }
  assert.deepEqual(subPagesOf("about"), []);
});

test("a category added to settings.category/v1 brings its own group, tabs, switch, availability and old names", () => {
  const removers = [
    categorySlot.add({ id: "demoTools", group: "extensions", tabs: ["demoTools", "demoToolsMore"], feature: "demo", aliases: ["demo-old"], component: () => null }, "demo"),
    categorySlot.add({ id: "demoToolsMore", feature: "demo", available: ({ mac }) => !mac, component: () => null }, "demo"),
  ];
  try {
    const groups = settingsGroups();
    assert.equal(groups.find((group) => group.label === "extensions").categories.at(-1), "demoTools");
    assert.deepEqual(groups.at(-1), { label: null, categories: ["about"] });
    assert.deepEqual(entryPages("demoTools"), ["demoTools", "demoToolsMore"]);
    assert.equal(sidebarItemOf("demoToolsMore"), "demoTools");
    assert.equal(isCategoryAvailable("demoToolsMore", new Set(), true), false);
    assert.equal(isCategoryAvailable("demoToolsMore", new Set(), false), true);
    const allOn = Object.fromEntries(Object.keys(FEATURE_PAGES).map((feature) => [feature, true]));
    assert.equal(pagesOfFeaturesOff(allOn).size, 0);
    assert.deepEqual([...pagesOfFeaturesOff({ ...allOn, demo: false })].sort(), ["demoTools", "demoToolsMore"]);
    assert.equal(settingsCategoryFor("demo-old"), "demoTools");
  } finally {
    for (const remove of removers) remove();
  }
  assert.ok(!settingsCategories().includes("demoTools"));
  assert.equal(isCategoryAvailable("demoToolsMore", new Set(), false), false);
  assert.equal(settingsCategoryFor("demo-old"), null);
});

test("applyAutoSince tags new top-level settings as next, skips indented and opted-out rows, preserves history and prunes expired versions", () => {
  const baseEntries = [
    { page: "general", "zh-CN": { group: "基础", title: "语言" }, en: { group: "Basic", title: "Language" } },
    { page: "themeStyle", since: "0.3.14-beta.1", "zh-CN": { group: "外观", title: "外观模式" }, en: { group: "Look", title: "Appearance" } },
    { page: "music", since: "0.3.10", "zh-CN": { group: "歌词", title: "歌词偏移" }, en: { group: "Lyrics", title: "Lyric offset" } },
  ];
  const currentEntries = [
    ...baseEntries,
    { page: "general", since: "0.3.13", "zh-CN": { group: "基础", title: "开机自启" }, en: { group: "Basic", title: "Startup" } },
  ];
  const collected = [
    { page: "general", "zh-CN": { group: "基础", title: "界面语言" }, en: { group: "Basic", title: "Language" } },
    { page: "themeStyle", "zh-CN": { group: "外观", title: "外观模式" }, en: { group: "Look", title: "Appearance" } },
    { page: "music", "zh-CN": { group: "歌词", title: "歌词偏移" }, en: { group: "Lyrics", title: "Lyric offset" } },
    { page: "themeStyle", "zh-CN": { group: "字体", title: "字体大小" }, en: { group: "Font", title: "Font size" } },
    { page: "themeStyle", indent: true, "zh-CN": { group: "字体", title: "字重细节" }, en: { group: "Font", title: "Weight details" } },
    { page: "themeStyle", since: "off", "zh-CN": { group: "字体", title: "改名测试" }, en: { group: "Font", title: "Renamed item" } },
    { page: "themeStyle", indent: true, since: "next", "zh-CN": { group: "字体", title: "重点子项" }, en: { group: "Font", title: "Key sub-item" } },
  ];

  const { entries, autoTagged, expired } = applyAutoSince(collected, {
    baseEntries,
    currentEntries,
    currentVersion: "0.3.14",
    keepBases: 2,
  });
  assert.deepEqual(expired, ["0.3.10"]);
  assert.deepEqual(autoTagged.map((item) => item["zh-CN"].title), ["字体大小"]);
  assert.equal(entries[0].since, undefined, "renaming only one locale does not trigger a false NEW");
  assert.equal(entries[1].since, "0.3.14-beta.1", "recent historical version is preserved");
  assert.equal(entries[2].since, undefined, "expired version beyond keepBases is pruned");
  assert.equal(entries[3].since, "next", "new top-level row is auto-tagged as next");
  assert.equal(entries[4].since, undefined, "indented child row is skipped by auto-tagging");
  assert.equal(entries[5].since, undefined, "explicit since=\"off\" opts out of auto-tagging");
  assert.equal(entries[6].since, "next", "explicit since=\"next\" still works on indented rows");
  assert.ok(entries.every((entry) => !("indent" in entry)));
  assert.equal(latestReleaseTag(["v0.3.13", "v0.3.14-beta.1", "sdk-v0.5.0", "v0.3.14-beta.2"]), "v0.3.14-beta.2");
});

test("a setting that moved to another page keeps its age instead of showing as new", () => {
  const old = (page, title, en, since) => ({ page, ...(since ? { since } : {}), "zh-CN": { group: "", title }, en: { group: "", title: en } });
  const { entries, autoTagged } = applyAutoSince(
    [old("behaviorPower", "省电模式", "Power saver"), old("behaviorPower", "游戏勿扰", "Do not disturb"), old("general", "音量", "Volume"), old("sounds", "音量", "Volume")],
    { baseEntries: [old("behavior", "省电模式", "Power saver", "0.3.16"), old("behavior", "游戏勿扰", "Do not disturb"), old("sounds", "音量", "Volume")], currentVersion: "0.3.17" },
  );
  assert.deepEqual(entries.map((entry) => entry.since), ["0.3.16", undefined, "next", undefined], "a row still on its old page did not move, so the other one is new");
  assert.deepEqual(autoTagged.map((entry) => entry.page), ["general"]);
});

test("committed searchIndex.json and whatsNewIndex.json stay in sync with valid since values", () => {
  const search = JSON.parse(readFileSync("src/desktop/ui/windows/settings/searchIndex.json", "utf8"));
  const whatsNew = JSON.parse(readFileSync("src/desktop/ui/windows/settings/whatsNewIndex.json", "utf8"));
  const expected = buildWhatsNewIndex(search.entries);
  assert.deepEqual(whatsNew.entries, expected);
  const validSince = /^(?:next|\d+\.\d+\.\d+(?:-beta\.\d+)?)$/;
  for (const entry of whatsNew.entries) {
    assert.match(entry.since, validSince, `${entry.page}:${entry["zh-CN"].title}`);
  }
});

test("AI services leads the last group, stays when translation or AI Agent is off, and search finds its moved rows", () => {
  assert.equal(SETTINGS_GROUPS.find((group) => group.label === "extensions")?.categories[0], "aiServices");
  const allOn = Object.fromEntries(Object.keys(FEATURE_PAGES).map((feature) => [feature, true]));
  assert.ok(!pagesOfFeaturesOff({ ...allOn, translation: false, agents: false }).has("aiServices"));
  assert.equal(settingsCategoryFor("aiServices"), "aiServices");
  const entries = JSON.parse(readFileSync("src/desktop/ui/windows/settings/searchIndex.json", "utf8")).entries;
  const pagesFor = (query, locale = "zh-CN") => searchSettingsRows(query, entries, locale, LOCALES, () => "").map((hit) => hit.page);
  assert.equal(pagesFor("API 密钥")[0], "aiServices");
  assert.equal(pagesFor("API key", "en")[0], "aiServices");
  assert.ok(pagesFor("Ollama").includes("aiServices"));
  assert.ok(!entries.some((entry) => entry.page === "translation" && entry["zh-CN"].title === "API 密钥"));
  const describe = (page) => `${CATEGORY_TEXT[page] ?? ""} ${CATEGORY_TEXT.keywords[page] ?? ""}`;
  assert.ok(searchCategories("Ollama", describe).includes("aiServices"));
  assert.ok(searchCategories("翻译服务", describe).includes("translation"));
});

test("Mac-only hover haptic settings are visible in macOS search and hidden on Windows (G3)", () => {
  const entries = [
    row("behavior", { group: "开合动画", title: "动画速度" }, { group: "Open and close", title: "Animation speed" }),
    { ...row("behavior", { group: "开合动画", title: "鼠标进岛时触控板轻震" }, { group: "Open and close", title: "Trackpad haptic on island hover" }), os: "mac" },
    { ...row("behavior", { group: "开合动画", title: "震动强度" }, { group: "Open and close", title: "Haptic strength" }), os: "mac" },
  ];
  const macTitles = new Set(visibleSearchEntries(entries, { mac: true, topInset: false }).map((entry) => entry["zh-CN"].title));
  const winTitles = new Set(visibleSearchEntries(entries, { mac: false, topInset: true }).map((entry) => entry["zh-CN"].title));
  assert.ok(macTitles.has("动画速度"));
  assert.ok(macTitles.has("鼠标进岛时触控板轻震"));
  assert.ok(macTitles.has("震动强度"));
  assert.ok(winTitles.has("动画速度"));
  assert.ok(!winTitles.has("鼠标进岛时触控板轻震"));
  assert.ok(!winTitles.has("震动强度"));
});

test("On a Mac, search shows the Mac name of a row, still finds it by its Windows name, and leaves out Windows-only rows", () => {
  const entries = JSON.parse(readFileSync("src/desktop/ui/windows/settings/searchIndex.json", "utf8")).entries;
  const titles = (query, mac) => searchSettingsRows(query, visibleSearchEntries(entries, { mac, topInset: false }), "zh-CN", LOCALES, () => "").map((hit) => hit.text.title);
  assert.ok(titles("登录时打开", true).includes("登录时打开"));
  assert.ok(titles("开机自启动", true).includes("登录时打开"));
  assert.ok(titles("开机自启动", false).includes("开机自启动"));
  assert.ok(!titles("win+v", true).some((title) => title.includes("Win+V")));
  assert.ok(titles("win+v", false).some((title) => title.includes("Win+V")));
});

test("mergePlatforms marks rows one system lacks and keeps the Mac name next to the Windows one", () => {
  const entry = (title) => row("general", { group: "", title }, { group: "", title });
  const names = [{ page: "general", from: { "zh-CN": "托盘", en: "托盘" }, to: { "zh-CN": "菜单栏", en: "菜单栏" } }];
  const merged = mergePlatforms([entry("语言"), entry("托盘"), entry("仅 Windows")], [entry("语言"), entry("菜单栏"), entry("仅 Mac")], names);
  assert.deepEqual(merged.map((item) => [item["zh-CN"].title, item.os, item.mac?.en]), [["语言", undefined, undefined], ["托盘", undefined, "菜单栏"], ["仅 Windows", "windows", undefined], ["仅 Mac", "mac", undefined]]);
});

test("Pages come back by how well their name fits, and a sentence falls back to the words it contains", () => {
  const page = (name, keywords) => ({ name, entry: "", group: "", keywords });
  assert.ok(pageScore(page("通知中心", "提醒 静音"), "静音") > pageScore(page("跨设备同步", "同步 云盘"), "静音"));
  assert.ok(pageScore(page("跨设备同步", "云盘"), "同步") > pageScore(page("通用", "同步"), "同步"));
  assert.deepEqual(looserQueries("截图保存在哪里", "截图 保存 截图快捷键"), ["截图 保存", "截图", "保存"]);
  assert.deepEqual(looserQueries("zzqxjv", "截图"), []);
  assert.deepEqual(looserQueries("不存在的设置", "截图 设置"), []);
});

test("Every dependent row and the row it waits for exist in the search index, in both languages", () => {
  const entries = JSON.parse(readFileSync("src/desktop/ui/windows/settings/searchIndex.json", "utf8")).entries;
  for (const [locale, text] of [["zh-CN", zhSettings], ["en", enSettings]]) {
    const known = new Set(entries.map((entry) => `${entry.page}/${entry[locale].title}`));
    for (const need of ROW_NEEDS) {
      for (const title of [...need.rows(text), need.parent(text)]) assert.ok(known.has(`${need.page}/${title}`), `${need.page}/${title} (${locale})`);
    }
  }
});

test("turning off a plugin-backed settings page puts it in hiddenPages and filters its rows out of search", () => {
  const allOn = Object.fromEntries(Object.keys(FEATURE_PAGES).map((feature) => [feature, true]));
  const hidden = pagesOfFeaturesOff(allOn, undefined, (id) => id !== "sync");
  assert.ok(hidden.has("generalSync"));
  const entries = JSON.parse(readFileSync("src/desktop/ui/windows/settings/searchIndex.json", "utf8")).entries;
  assert.ok(entries.some((entry) => entry.page === "generalSync"));
  const visible = visibleSearchEntries(entries, { mac: false, topInset: false, hidden });
  assert.ok(!visible.some((entry) => entry.page === "generalSync"));
});
