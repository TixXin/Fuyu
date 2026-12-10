import assert from "node:assert/strict";
import test from "node:test";
import { featureStats, groupCategories, nextCursor, resolveActiveEntry, siblingsForEntry, tabsForEntry } from "../src/model.ts";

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

test("groupCategories puts top-level visible entries into ordered sections and skips overview and sub-tabs", () => {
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
});

test("resolveActiveEntry, tabsForEntry, and siblingsForEntry track tabbed entries and group siblings", () => {
  const list = [
    cat("general", { group: "basics", tabs: ["general", "generalData"] }),
    cat("generalData", { group: null }),
    cat("appearance", { group: "basics" }),
    cat("todos", { group: "features" }),
  ];
  const entry = resolveActiveEntry("generalData", list);
  assert.equal(entry?.id, "general");
  assert.deepEqual(tabsForEntry(entry, list).map((item) => item.id), ["general", "generalData"]);
  assert.deepEqual(siblingsForEntry(entry, list).map((item) => item.id), ["general", "appearance"]);
});

test("featureStats counts only available features and nextCursor wraps cleanly", () => {
  assert.deepEqual(
    featureStats([
      { id: "todos", label: "Todos", enabled: true, available: true, toggle() {} },
      { id: "music", label: "Music", enabled: false, available: true, toggle() {} },
      { id: "winOnly", label: "Win", enabled: true, available: false, toggle() {} },
    ]),
    { on: 1, total: 2 },
  );
  assert.equal(nextCursor(0, -1, 4), 3);
  assert.equal(nextCursor(3, 1, 4), 0);
  assert.equal(nextCursor(0, 1, 0), 0);
});
