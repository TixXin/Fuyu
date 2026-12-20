import assert from "node:assert/strict";
import test from "node:test";
import { FIRST_HINTS } from "../../../src/desktop/ui/windows/island/first-hints/catalog.ts";
import {
  dueHints,
  EMPTY_FIRST_HINTS,
  markFirstHintDismissed,
  markFirstHintShown,
  markIslandOpened,
  nextFirstHint,
  normalizeFirstHints,
  setFirstHintsOff,
} from "../../../src/desktop/ui/windows/island/first-hints/hints.ts";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/island.ts";
import { requestSettingsFocus, takeFocusRequest } from "../../../src/desktop/ui/windows/settings/storage.ts";

const day = (d, h = 10) => new Date(2026, 10, d, h).getTime();
const spec = (id) => FIRST_HINTS.find((item) => item.id === id);
const context = { pageSwipe: true, islandExpandShortcut: "" };
const opened = (times) => {
  let state = EMPTY_FIRST_HINTS;
  for (let i = 0; i < times; i += 1) state = markIslandOpened(state);
  return state;
};

test("bad or old data reads as nothing seen, and old saves keep what they had", () => {
  assert.deepEqual(normalizeFirstHints(null), EMPTY_FIRST_HINTS);
  assert.deepEqual(normalizeFirstHints("x"), EMPTY_FIRST_HINTS);
  assert.deepEqual(
    normalizeFirstHints({ dismissed: ["tuck", "", 3, "tuck"], shown: { agent: 2, "bad id": 3, message: -1 }, lastShownAt: "x" }),
    { dismissed: ["tuck"], shown: { agent: 2 }, lastShownAt: 0, opens: 0, off: false },
  );
  assert.deepEqual(normalizeFirstHints({ opens: 7.9, off: true }), { ...EMPTY_FIRST_HINTS, opens: 7, off: true });
});

test("every tip in the catalog has its own text in both languages and a showing limit", () => {
  const ids = FIRST_HINTS.map((item) => item.id);
  assert.equal(new Set(ids).size, ids.length);
  for (const item of FIRST_HINTS) {
    assert.ok(zhCN.firstHint.tips[item.id] && en.firstHint.tips[item.id], `${item.id} has text`);
    assert.ok(item.max >= 1 && item.max <= 3, `${item.id} shows a few times at most`);
    assert.ok(Boolean(item.signal) !== (item.afterOpens !== undefined), `${item.id} has exactly one trigger`);
  }
  assert.deepEqual(Object.keys(zhCN.firstHint.tips).sort(), [...ids].sort());
});

test("one hint a day, first due first", () => {
  const due = dueHints(FIRST_HINTS, new Set(["message", "agent"]), EMPTY_FIRST_HINTS, context);
  assert.equal(nextFirstHint(EMPTY_FIRST_HINTS, due, day(13))?.id, "agent");
  const state = markFirstHintShown(EMPTY_FIRST_HINTS, "agent", day(13, 9));
  assert.equal(nextFirstHint(state, due, day(13, 23)), null);
  assert.equal(nextFirstHint(state, due, day(14, 0))?.id, "agent");
});

test("a dismissed hint never returns, an ignored one stops at its limit", () => {
  const due = [spec("agent"), spec("tuck")];
  const dismissed = markFirstHintDismissed(EMPTY_FIRST_HINTS, "agent");
  assert.equal(nextFirstHint(dismissed, due, day(20))?.id, "tuck");
  let state = EMPTY_FIRST_HINTS;
  for (let i = 0; i < spec("tuck").max; i += 1) state = markFirstHintShown(state, "tuck", day(1 + i));
  assert.equal(nextFirstHint(state, [spec("tuck")], day(25)), null);
});

test("tips about things people miss wait for the island to be used, and for a few quiet days", () => {
  assert.deepEqual(dueHints(FIRST_HINTS, new Set(), opened(4), context).map((item) => item.id), []);
  assert.deepEqual(dueHints(FIRST_HINTS, new Set(), opened(5), context).map((item) => item.id), ["collapsedMenu"]);
  const later = markFirstHintShown(opened(12), "collapsedMenu", day(10));
  const due = dueHints(FIRST_HINTS, new Set(), later, context);
  assert.equal(nextFirstHint(later, due, day(11))?.id, undefined);
  assert.equal(nextFirstHint(later, due, day(12, 11))?.id, "collapsedMenu");
});

test("a tip that does not apply to this setup is never due", () => {
  const state = opened(30);
  const ids = (given) => dueHints(FIRST_HINTS, new Set(), state, given).map((item) => item.id);
  assert.ok(ids(context).includes("pageSwipe") && ids(context).includes("expandShortcut"));
  assert.ok(!ids({ pageSwipe: false, islandExpandShortcut: "Alt+Space" }).includes("pageSwipe"));
  assert.ok(!ids({ pageSwipe: true, islandExpandShortcut: "Alt+Space" }).includes("expandShortcut"));
});

test("turning tips off stops every hint until turned back on", () => {
  const due = dueHints(FIRST_HINTS, new Set(["agent"]), opened(50), context);
  const off = setFirstHintsOff(opened(50), true);
  assert.equal(nextFirstHint(off, due, day(5)), null);
  assert.equal(nextFirstHint(setFirstHintsOff(off, false), due, day(5))?.id, "agent");
});

test("quietMode opens the full screen and power settings tab while expandShortcut still opens shortcuts", () => {
  assert.deepEqual(spec("quietMode")?.action, { kind: "settings", section: "behaviorPower" });
  assert.deepEqual(spec("expandShortcut")?.action, { kind: "settings", section: "shortcuts" });

  const store = new Map();
  const prevWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
  Object.defineProperty(globalThis, "window", {
    configurable: true,
    value: {
      localStorage: {
        getItem: (key) => store.get(key) ?? null,
        setItem: (key, value) => { store.set(key, String(value)); },
        removeItem: (key) => { store.delete(key); },
      },
    },
  });
  try {
    requestSettingsFocus("behaviorPower");
    assert.equal(takeFocusRequest()?.section, "behaviorPower");
  } finally {
    if (prevWindow) Object.defineProperty(globalThis, "window", prevWindow);
    else delete globalThis.window;
  }
});
