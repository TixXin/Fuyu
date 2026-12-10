import assert from "node:assert/strict";
import test from "node:test";
import {
  buildSearchItems,
  featureStats,
  groupCategories,
  groupLabelFor,
  nextCursor,
  parentEntryFor,
  resolveActiveEntry,
  siblingsForEntry,
  splitSections,
  tabsForEntry,
} from "../src/model.ts";

const Icon = () => null;
const cat = (id, extra = {}) => ({
  id,
  label: id,
  group: "basics",
  icon: Icon,
  available: true,
  hidden: false,
  pageWidth: "standard",
  unread: false,
  ...extra,
});

test("groupCategories and splitSections place grouped entries in main sections and ungrouped entries in footer", () => {
  const list = [
    cat("overview", { group: null }),
    cat("general", { group: "basics", tabs: ["general", "generalData"] }),
    cat("generalData", { group: null }),
    cat("todos", { group: "features" }),
    cat("hiddenFeature", { group: "features", hidden: true }),
    cat("agents", { group: "agents" }),
    cat("pluginsV3", { group: "extensions" }),
    cat("about", { group: null }),
  ];
  const sections = groupCategories(list);
  assert.deepEqual(
    sections.map((section) => [section.key, section.items.map((item) => item.id)]),
    [
      ["basics", ["general"]],
      ["features", ["todos"]],
      ["agents", ["agents"]],
      ["extensions", ["pluginsV3"]],
      ["other", ["about"]],
    ],
  );
  const split = splitSections(list);
  assert.deepEqual(split.main.map((section) => section.key), ["basics", "features", "agents", "extensions"]);
  assert.deepEqual(split.footer.map((item) => item.id), ["about"]);
});

test("resolveActiveEntry, parentEntryFor, tabsForEntry, and siblingsForEntry track tabbed and nested pages", () => {
  const list = [
    cat("general", { group: "basics", tabs: ["general", "generalData"] }),
    cat("generalData", { group: null }),
    cat("appearance", { group: "basics" }),
    cat("themeStyle", { group: null, parent: "appearance" }),
    cat("todos", { group: "features" }),
  ];
  const entry = resolveActiveEntry("generalData", list);
  assert.equal(entry?.id, "general");
  assert.deepEqual(tabsForEntry(entry, list).map((item) => item.id), ["general", "generalData"]);
  assert.deepEqual(siblingsForEntry(entry, list).map((item) => item.id), ["general", "appearance"]);
  assert.equal(parentEntryFor("themeStyle", list)?.id, "appearance");
  assert.equal(parentEntryFor("appearance", list), null);
});

test("buildSearchItems puts matching pages ahead of row hits and respects maxItems", () => {
  const list = [
    cat("overview", { group: null, label: "概览" }),
    cat("appearance", { group: "basics", label: "外观" }),
    cat("hidden", { group: "features", label: "外观隐藏", hidden: true }),
  ];
  const rows = [
    { page: "appearance", pageLabel: "外观", title: "外观主题", group: "主题" },
    { page: "general", pageLabel: "通用", title: "外观缩放" },
  ];
  const items = buildSearchItems("外观", list, rows, 2);
  assert.equal(items.length, 2);
  assert.equal(items[0].kind, "page");
  assert.equal(items[0].category.id, "appearance");
  assert.equal(items[1].kind, "row");
  assert.equal(items[1].hit.title, "外观主题");
});

test("groupLabelFor prefers host labels and falls back cleanly", () => {
  const fallback = { basics: "基础", features: "功能", agents: "AI Agent", extensions: "扩展", other: "更多" };
  assert.equal(groupLabelFor("basics", { basics: "Core" }, fallback), "Core");
  assert.equal(groupLabelFor("other", { basics: "Core" }, fallback), "更多");
});

test("featureStats counts only available features and nextCursor wraps cleanly", () => {
  assert.deepEqual(
    featureStats([
      { id: "todos", categoryId: "todos", label: "Todos", enabled: true, available: true, toggle() {} },
      { id: "music", categoryId: "music", label: "Music", enabled: false, available: true, toggle() {} },
      { id: "winOnly", categoryId: "winOnly", label: "Win", enabled: true, available: false, toggle() {} },
    ]),
    { on: 1, total: 2 },
  );
  assert.equal(nextCursor(0, -1, 4), 3);
  assert.equal(nextCursor(3, 1, 4), 0);
  assert.equal(nextCursor(0, 1, 0), 0);
});
