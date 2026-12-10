import assert from "node:assert/strict";
import { test } from "node:test";
import { loadPinyin } from "../../../src/desktop/ui/lib/pinyin/pinyin.ts";
import { matchScore, parseInput, rankEntries, recordUse, usageKey } from "../../../src/desktop/ui/features/search/match.ts";
import { isPinned, MAX_PINS, normalizeSearchPins, pinItem, pinShortcutIndex, pinShortcutLabel, pinShortcutRangeLabel, reorderPins, resolvePinnedItems, unpinItem } from "../../../src/desktop/ui/features/search/pins.ts";
import { normalizeSearchUsage } from "../../../src/desktop/ui/features/search/storage.ts";
import { clipboardSearchItems } from "../../../src/desktop/ui/features/clipboard/host/searchSource.mjs";
import { todoSearchItems, todoSearchSource } from "../../../src/desktop/ui/features/todos/host/searchSource.mjs";

const pinyin = await loadPinyin();
const label = { "zh-CN": "来源", en: "Source" };
const sources = [
  { id: "launcher", label, icon: null, keyword: null, order: 10 },
  { id: "commands", label, icon: null, keyword: null, order: 40 },
  { id: "files", label, icon: null, keyword: "f", order: 70 },
];
const rank = (text, catalog, extra = {}) =>
  rankEntries({ input: parseInput(text, sources, catalog), catalog, found: [], sources, usage: {}, now: 0, pinyin, ...extra });

test("a source keyword scopes the rest of the input, an item keyword lists its items, anything else is plain text", () => {
  const catalog = [{ source: "commands", id: "w", title: "Weather", keyword: "wt" }];
  assert.deepEqual(parseInput("f  report ", sources, catalog), { text: "report", source: "files", itemKeyword: null });
  assert.deepEqual(parseInput("WT now", sources, catalog), { text: "now", source: null, itemKeyword: "wt" });
  assert.deepEqual(parseInput("fox", sources, catalog), { text: "fox", source: null, itemKeyword: null });
  assert.deepEqual(parseInput("x y", sources, catalog), { text: "x y", source: null, itemKeyword: null });
});

test("Chinese titles are found by full pinyin and by initials, and English by word initials", () => {
  assert.ok(matchScore("wx", "微信", pinyin) >= 0.8);
  assert.ok(matchScore("weixin", "微信", pinyin) >= 0.75);
  assert.ok(matchScore("xin", "微信", pinyin) > 0);
  assert.ok(matchScore("vsc", "Visual Studio Code", pinyin) >= 0.8);
  assert.equal(matchScore("wx", "微信", null), 0);
  assert.equal(matchScore("zz", "微信", pinyin), 0);
});

test("a better match wins, the same app from two sources shows once, and what was used often climbs", () => {
  const catalog = [
    { source: "commands", id: "c", title: "打开设置" },
    { source: "launcher", id: "a", title: "设置", dedupe: "/apps/settings" },
    { source: "launcher", id: "b", title: "系统设置", dedupe: "/apps/settings" },
  ];
  assert.deepEqual(rank("shezhi", catalog).map((entry) => entry.id), ["a", "c"]);
  const usage = { [usageKey("commands", "c")]: { count: 10, at: 0 } };
  assert.deepEqual(rank("shezhi", catalog, { usage }).map((entry) => entry.id), ["c", "a"]);
});

test("an empty box lists recently used items newest first, and usage keeps only the newest entries", () => {
  const catalog = [{ source: "commands", id: "a", title: "A" }, { source: "commands", id: "b", title: "B" }, { source: "commands", id: "c", title: "C" }];
  let usage = {};
  usage = recordUse(usage, catalog[0], 1);
  usage = recordUse(usage, catalog[1], 2);
  usage = recordUse(usage, catalog[0], 3);
  assert.deepEqual(rank("", catalog, { usage }).map((entry) => entry.id), ["a", "b"]);
  assert.equal(usage[usageKey("commands", "a")].count, 2);
  assert.deepEqual(Object.keys(recordUse(usage, catalog[2], 4, 2)).sort(), [usageKey("commands", "a"), usageKey("commands", "c")].sort());
  const kept = usageKey("commands", "a");
  assert.deepEqual(normalizeSearchUsage({ version: 1, items: { [kept]: { count: 2, at: 5 }, [usageKey("x", "y")]: { count: "x", at: 1 }, plain: { count: 1, at: 1 } } }), { [kept]: { count: 2, at: 5 } });
  assert.deepEqual(normalizeSearchUsage("junk"), {});
});

test("the clipboard source leaves out masked and cut-off texts and copies the whole text", () => {
  const items = clipboardSearchItems(
    {
      items: [
        { id: "1", text: "\n  first line\nsecond", truncated: false, copiedAt: 1_700_000_000_000, favorite: true },
        { id: "2", text: "sk-a••••••••", truncated: false, copiedAt: 0, favorite: false },
        { id: "3", text: "long", truncated: true, copiedAt: 0, favorite: false },
        { id: "4", text: "   ", truncated: false, copiedAt: 0, favorite: false },
      ],
    },
    "en",
  );
  assert.deepEqual(items.map((item) => [item.id, item.title, item.copy]), [["1", "first line", "\n  first line\nsecond"]]);
  assert.match(items[0].subtitle, /^Favorite · .+ · 2 lines$/);
});

test("the todos source lists open and planned todos and opens the todo page", async () => {
  const day = {
    todos: [
      { id: "a", title: "写周报", completed: false, project: "工作", deadline: "2026-12-01" },
      { id: "b", title: "done", completed: true },
    ],
    scheduled: [{ id: "c", title: "体检", date: "2026-12-03" }],
  };
  assert.deepEqual(todoSearchItems(day, "zh-CN").map((item) => [item.id, item.subtitle]), [["a", "工作 · 截止 2026-12-01"], ["c", "计划于 2026-12-03"]]);
  const source = todoSearchSource(async (method) => (method === "list" ? day : null));
  assert.equal((await source.items({ locale: "en" })).length, 2);
  assert.deepEqual(source.run(), { page: "todo" });
});

test("pinned items normalize corrupt data, deduplicate, cap at 9, refresh metadata, and reorder without mutating", () => {
  const valid = Array.from({ length: 11 }, (_, i) => ({
    source: "launcher",
    id: `app-${i}`,
    title: `App ${i}`,
    subtitle: i === 0 ? "  Editor  " : "",
    icon: i === 0 ? "code" : undefined,
    pinnedAt: 1000 + i,
  }));
  const normalized = normalizeSearchPins({
    version: 1,
    items: [
      null,
      { source: "", id: "bad", title: "Bad", pinnedAt: 1 },
      { source: "launcher", id: "app-0", title: "App 0", pinnedAt: Number.NaN },
      valid[0],
      { ...valid[0], title: "Duplicate 0" },
      ...valid.slice(1),
    ],
  });
  assert.equal(normalized.length, MAX_PINS);
  assert.deepEqual(normalized[0], { source: "launcher", id: "app-0", title: "App 0", subtitle: "Editor", icon: "code", pinnedAt: 1000 });
  assert.equal(normalized[8].id, "app-8");
  assert.deepEqual(normalizeSearchPins({ version: 2, items: [valid[0]] }), []);
  assert.deepEqual(normalizeSearchPins("corrupt"), []);

  let pins = [];
  for (let i = 0; i < MAX_PINS; i += 1) {
    const res = pinItem(pins, { source: "launcher", id: `p-${i}`, title: `Pin ${i}` }, 10 + i);
    assert.equal(res.added, true);
    assert.equal(res.full, false);
    pins = res.pins;
  }
  const full = pinItem(pins, { source: "launcher", id: "overflow", title: "Overflow" }, 999);
  assert.equal(full.full, true);
  assert.equal(full.added, false);
  assert.equal(full.pins.length, MAX_PINS);

  const refreshed = pinItem(pins, { source: "launcher", id: "p-2", title: "Pin Two", subtitle: "Updated" }, 500);
  assert.equal(refreshed.full, false);
  assert.equal(refreshed.added, false);
  assert.equal(refreshed.pins[2].title, "Pin Two");
  assert.equal(refreshed.pins[2].pinnedAt, 12);

  const reordered = reorderPins(refreshed.pins, 2, 0);
  assert.equal(reordered[0].id, "p-2");
  assert.equal(reordered[1].id, "p-0");
  assert.equal(refreshed.pins[0].id, "p-0");
  assert.deepEqual(reorderPins(reordered, -1, 2), reordered);
  assert.deepEqual(reorderPins(reordered, 1, 99), reordered);

  assert.equal(isPinned(reordered, { source: "launcher", id: "p-2" }), true);
  const removed = unpinItem(reordered, { source: "launcher", id: "p-2" });
  assert.equal(isPinned(removed, { source: "launcher", id: "p-2" }), false);
  assert.equal(removed.length, MAX_PINS - 1);

  const resolved = resolvePinnedItems(
    [
      { source: "launcher", id: "p-0", title: "Old Name", pinnedAt: 10 },
      { source: "files", id: "/docs/a.pdf", title: "a.pdf", subtitle: "/docs", pinnedAt: 11 },
    ],
    [{ source: "launcher", id: "p-0", title: "Live Name", subtitle: "Fresh", icon: "app-window" }],
  );
  assert.deepEqual(resolved[0], { source: "launcher", id: "p-0", title: "Live Name", subtitle: "Fresh", icon: "app-window", pinnedAt: 10 });
  assert.equal(resolved[1].title, "a.pdf");
});

test("pin shortcut matching handles Windows Alt+1..9 and macOS Cmd+1..9 and rejects conflicting modifiers", () => {
  const base = { key: "1", code: "Digit1", altKey: false, metaKey: false, ctrlKey: false, shiftKey: false, repeat: false, isComposing: false };
  assert.equal(pinShortcutIndex({ ...base, altKey: true }, false), 0);
  assert.equal(pinShortcutIndex({ ...base, key: "¡", code: "Digit9", altKey: true }, false), 8);
  assert.equal(pinShortcutIndex({ ...base, key: "3", code: undefined, altKey: true }, false), 2);
  assert.equal(pinShortcutIndex({ ...base, metaKey: true }, false), null);
  assert.equal(pinShortcutIndex({ ...base, altKey: true, ctrlKey: true }, false), null);
  assert.equal(pinShortcutIndex({ ...base, altKey: true, shiftKey: true }, false), null);
  assert.equal(pinShortcutIndex({ ...base, altKey: true, repeat: true }, false), null);
  assert.equal(pinShortcutIndex({ ...base, altKey: true, isComposing: true }, false), null);
  assert.equal(pinShortcutIndex({ ...base, key: "0", code: "Digit0", altKey: true }, false), null);

  assert.equal(pinShortcutIndex({ ...base, metaKey: true }, true), 0);
  assert.equal(pinShortcutIndex({ ...base, altKey: true }, true), null);
  assert.equal(pinShortcutLabel(4, false), "Alt+4");
  assert.equal(pinShortcutLabel(4, true), "⌘4");
  assert.equal(pinShortcutRangeLabel(false), "Alt+1–9");
  assert.equal(pinShortcutRangeLabel(true), "⌘1–9");
});
