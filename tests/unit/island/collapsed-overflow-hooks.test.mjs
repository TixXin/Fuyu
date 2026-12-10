import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import * as collapsedFitStoreModule from "../../../src/desktop/ui/windows/island/collapsedFitStore.ts";
import * as collapsedOverflowModule from "../../../src/desktop/ui/windows/island/collapsedOverflow.ts";
import * as settingsLimitsModule from "../../../src/desktop/ui/lib/settings/settingsLimits.ts";

class FakeElement {
  constructor({ tag = "span", classes = [], attrs = {}, width = 0, clientWidth = width, scrollWidth = width, left = 0, text = "", style = {}, children = [] } = {}) {
    this.tag = tag;
    this.classSet = new Set(classes);
    this.attrs = new Map(Object.entries(attrs));
    this.offsetWidth = width;
    this.clientWidth = clientWidth;
    this.scrollWidth = scrollWidth;
    this.left = left;
    this.ownText = text;
    this.style = { position: "static", columnGap: "0px", paddingLeft: "0px", paddingRight: "0px", ...style };
    this.parent = null;
    this.setChildren(children);
  }
  setChildren(children) {
    this.childNodes = children;
    this.children = children.filter((child) => child instanceof FakeElement);
    for (const child of this.children) child.parent = this;
  }
  get firstElementChild() { return this.children[0] ?? null; }
  get childElementCount() { return this.children.length; }
  get textContent() { return this.ownText + this.childNodes.map((child) => child.textContent ?? "").join(""); }
  get classList() { return { contains: (name) => this.classSet.has(name) }; }
  hasAttribute(name) { return this.attrs.has(name); }
  getAttribute(name) { return this.attrs.get(name) ?? null; }
  getBoundingClientRect() { return { left: this.left, right: this.left + this.offsetWidth, width: this.offsetWidth, height: 20 }; }
  getClientRects() { return this.attrs.has("data-bar-unit") ? [] : [this.getBoundingClientRect()]; }
  matches(selector) {
    return selector.split(",").some((part) => {
      const s = part.trim();
      if (s.startsWith(".")) return this.classSet.has(s.slice(1));
      if (s.startsWith("[") && s.endsWith("]")) {
        const body = s.slice(1, -1);
        const eq = body.indexOf("=");
        return eq < 0 ? this.hasAttribute(body) : this.getAttribute(body.slice(0, eq)) === body.slice(eq + 1).replaceAll('"', "");
      }
      return this.tag === s;
    });
  }
  closest(selector) {
    for (let node = this; node; node = node.parent) if (node.matches(selector)) return node;
    return null;
  }
  querySelectorAll(selector) {
    const out = [];
    const visit = (node) => {
      for (const child of node.children) {
        if (child.matches(selector)) out.push(child);
        visit(child);
      }
    };
    visit(this);
    return out;
  }
  querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
}

function createOverflowHooks() {
  const slots = [];
  let cursor = 0;
  let dirty = false;
  let layouts = [];
  let effects = [];
  const stats = { renders: 0, setStates: 0 };
  const react = {
    useState(initial) {
      const index = cursor++;
      if (!(index in slots)) slots[index] = typeof initial === "function" ? initial() : initial;
      return [slots[index], (next) => {
        stats.setStates += 1;
        const updated = typeof next === "function" ? next(slots[index]) : next;
        if (!Object.is(updated, slots[index])) { slots[index] = updated; dirty = true; }
      }];
    },
    useRef(initial) {
      const index = cursor++;
      if (!(index in slots)) slots[index] = { current: initial };
      return slots[index];
    },
    useLayoutEffect(effect, deps) {
      const index = cursor++;
      const prev = slots[index];
      if (!prev || !deps || deps.some((dep, i) => !Object.is(dep, prev.deps[i]))) {
        layouts.push(() => { prev?.cleanup?.(); slots[index] = { deps, cleanup: effect() }; });
      }
    },
    useEffect(effect, deps) {
      const index = cursor++;
      const prev = slots[index];
      if (!prev || !deps || deps.some((dep, i) => !Object.is(dep, prev.deps[i]))) {
        effects.push(() => { prev?.cleanup?.(); slots[index] = { deps, cleanup: effect() }; });
      }
    },
  };
  const compile = (relPath, modules) => {
    const code = ts.transpileModule(readFileSync(new URL(relPath, import.meta.url), "utf8"), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText;
    const exports = {};
    runInNewContext(code, {
      exports,
      require: (id) => modules[id],
      window: { setTimeout: () => 1, clearTimeout: () => {} },
      performance: { now: () => 1000 },
      getComputedStyle: (el) => el.style,
      Element: FakeElement,
      HTMLElement: FakeElement,
      Node: { TEXT_NODE: 3 },
      document: { createRange: () => { let node = null; return { selectNodeContents(n) { node = n; }, getBoundingClientRect: () => ({ left: node?.left ?? 0, right: node?.right ?? 0 }) }; } },
    });
    return exports;
  };
  const fitStore = { ...collapsedFitStoreModule, collapsedFit: collapsedFitStoreModule.createCollapsedFit() };
  const notchOverflow = compile("../../../src/desktop/ui/windows/island/useCollapsedOverflow.ts", {
    react,
    "./collapsedFitStore": fitStore,
    "./collapsedOverflow": collapsedOverflowModule,
    "./notch": { NOTCH_WING: 56, reportNotchWing: () => {} },
    "../../lib/settings/settingsLimits": settingsLimitsModule,
  });
  const pillOverflow = compile("../../../src/desktop/ui/windows/island/usePillOverflow.ts", {
    react,
    "./collapsedFitStore": fitStore,
    "./collapsedOverflow": collapsedOverflowModule,
    "./useCollapsedOverflow": notchOverflow,
  });
  const run = (renderOnce) => {
    let value;
    let depth = 0;
    stats.renders = 0;
    stats.setStates = 0;
    do {
      if (++depth > 50) throw new Error("Maximum update depth exceeded (React #185)");
      dirty = false;
      cursor = 0;
      layouts = [];
      effects = [];
      stats.renders += 1;
      value = renderOnce(value);
      for (const fn of layouts) fn();
    } while (dirty);
    for (const fn of effects) fn();
    return value;
  };
  return { usePillOverflow: pillOverflow.usePillOverflow, useCollapsedOverflow: notchOverflow.useCollapsedOverflow, notchOverflow, stats, run };
}

const fitUnit = (id, width) => ({
  unit: { key: id, ids: [id], movable: true },
  makeNode: () => new FakeElement({
    attrs: { "data-bar-unit": id },
    children: [new FakeElement({
      classes: ["island__collapsed-fit"],
      attrs: { "data-fit-item": id },
      width,
      children: [new FakeElement({ classes: ["island__collapsed-fit-inner"], width })],
    })],
  }),
});

test("usePillOverflow does not loop with React #185 when an empty 0px plugin item sits near the 520px cap", () => {
  const { usePillOverflow, stats, run } = createOverflowHooks();
  const entries = [fitUnit("pulse", 9), fitUnit("plugin-a", 140), fitUnit("empty-plugin", 0), fitUnit("plugin-b", 130)];
  const units = entries.map((e) => e.unit);
  const bar = new FakeElement({ classes: ["island__collapsed"], width: 520, style: { columnGap: "8px", paddingLeft: "14px", paddingRight: "14px" } });
  const barRef = { current: bar };
  const state = run((current) => {
    const shelved = current?.shelved ?? new Set();
    const open = new FakeElement({ classes: ["island__open-button"], style: { paddingLeft: "8px" }, children: [new FakeElement({ left: 8, width: 180, text: "待办" })] });
    const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 12 });
    const shown = entries.filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode());
    const chip = shelved.size > 0 ? [new FakeElement({ classes: ["island__more-chip"], width: 28 })] : [];
    bar.setChildren([shown[0], open, ...shown.slice(1), ...chip, quiet]);
    return usePillOverflow(true, true, units, barRef, { auto: true, keepChip: false, hasText: true, cap: 520 });
  });
  assert.equal(state.fitting, false);
  assert.equal(state.shelved.size, 0);
  assert.deepEqual(stats, { renders: 1, setStates: 0 });
});

test("usePillOverflow accounts for a pinned +N chip wider than 28px instead of looping with React #185", () => {
  const { usePillOverflow, run } = createOverflowHooks();
  const entries = [fitUnit("pulse", 9), fitUnit("plugin-a", 120), fitUnit("plugin-b", 110)];
  const units = entries.map((e) => e.unit);
  const bar = new FakeElement({ classes: ["island__collapsed"], width: 520, style: { columnGap: "8px", paddingLeft: "14px", paddingRight: "14px" } });
  const barRef = { current: bar };
  const state = run((current) => {
    const shelved = current?.shelved ?? new Set();
    const open = new FakeElement({ classes: ["island__open-button"], style: { paddingLeft: "8px" }, children: [new FakeElement({ left: 8, width: 180, text: "待办" })] });
    const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 12 });
    const shown = entries.filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode());
    const chip = new FakeElement({ classes: ["island__more-chip"], width: 44 });
    bar.setChildren([open, ...shown, chip, quiet]);
    return usePillOverflow(true, true, units, barRef, { auto: true, keepChip: true, hasText: true, cap: 520 });
  });
  assert.equal(state.fitting, true);
  assert.deepEqual([...state.shelved], ["plugin-b"]);
});

test("usePillOverflow does not loop with React #185 when reserved content exceeds cap with no positive-width units", () => {
  const { usePillOverflow, run } = createOverflowHooks();
  const empty = fitUnit("empty-only", 0);
  const bar = new FakeElement({ classes: ["island__collapsed"], width: 180, style: { columnGap: "8px", paddingLeft: "14px", paddingRight: "14px" } });
  const barRef = { current: bar };
  const state = run(() => {
    const open = new FakeElement({ classes: ["island__open-button"], style: { paddingLeft: "8px" }, children: [new FakeElement({ left: 8, width: 180, text: "待办" })] });
    const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 12 });
    bar.setChildren([open, empty.makeNode(), quiet]);
    return usePillOverflow(true, true, [empty.unit], barRef, { auto: true, keepChip: false, hasText: true, cap: 180 });
  });
  assert.equal(state.fitting, false);
  assert.equal(state.shelved.size, 0);
});

test("useCollapsedOverflow does not loop or re-render on first pass when shelved and moved are empty without forceChip", () => {
  const narrow = createOverflowHooks();
  const leftEntry = fitUnit("pulse", 9);
  const rightEntry = fitUnit("clock-1", 8);
  const bar = new FakeElement({ classes: ["island__collapsed"] });
  const left = new FakeElement({ width: 12, style: { columnGap: "4px", paddingLeft: "4px", paddingRight: "4px" } });
  const right = new FakeElement({ width: 56, style: { columnGap: "4px", paddingLeft: "4px", paddingRight: "4px" } });
  bar.setChildren([left, right]);
  const refs = { left: { current: left }, right: { current: right } };
  const narrowState = narrow.run((current) => {
    const shelved = current?.shelved ?? new Set();
    left.setChildren([leftEntry].filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode()));
    const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 10 });
    right.setChildren([...[rightEntry].filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode()), quiet]);
    return narrow.useCollapsedOverflow(true, true, { left: [leftEntry.unit], right: [rightEntry.unit] }, refs, { auto: true, forceChip: false, maxWing: 100 });
  });
  assert.equal(narrowState.fitting, false);
  assert.equal(narrowState.shelved.size, 0);
  assert.deepEqual(narrow.stats, { renders: 1, setStates: 0 });

  const emptyReserved = createOverflowHooks();
  const emptyEntry = fitUnit("empty-notch", 0);
  const resBar = new FakeElement({ classes: ["island__collapsed"] });
  const resLeft = new FakeElement({ width: 56, style: { columnGap: "4px", paddingLeft: "4px", paddingRight: "4px" } });
  const resRight = new FakeElement({ width: 56, style: { columnGap: "4px", paddingLeft: "4px", paddingRight: "4px" } });
  resBar.setChildren([resLeft, resRight]);
  const resRefs = { left: { current: resLeft }, right: { current: resRight } };
  const resState = emptyReserved.run(() => {
    resLeft.setChildren([leftEntry.makeNode()]);
    resRight.setChildren([emptyEntry.makeNode(), new FakeElement({ width: 48 }), new FakeElement({ classes: ["island__quiet-button"], width: 10 })]);
    return emptyReserved.useCollapsedOverflow(true, true, { left: [leftEntry.unit], right: [emptyEntry.unit] }, resRefs, { auto: true, forceChip: false, maxWing: 100 });
  });
  assert.equal(resState.fitting, false);
  assert.deepEqual(emptyReserved.stats, { renders: 1, setStates: 0 });
});

test("useCollapsedOverflow does not call setState or re-render when non-unit trail boxes trigger isUnbalanced while zones already fit", () => {
  const { useCollapsedOverflow, stats, run } = createOverflowHooks();
  const leftEntry = fitUnit("pulse", 9);
  const rightA = fitUnit("clock-1", 24);
  const rightB = fitUnit("clock-2", 24);
  const bar = new FakeElement({ classes: ["island__collapsed"] });
  const left = new FakeElement({ width: 92, style: { columnGap: "4px", paddingLeft: "4px", paddingRight: "4px" } });
  const right = new FakeElement({ width: 92, style: { columnGap: "4px", paddingLeft: "4px", paddingRight: "4px" } });
  bar.setChildren([left, right]);
  const refs = { left: { current: left }, right: { current: right } };
  const state = run((current) => {
    const shelved = current?.shelved ?? new Set();
    left.setChildren([leftEntry].filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode()));
    const trail = new FakeElement({ width: 6 });
    const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 10 });
    right.setChildren([...[rightA, rightB].filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode()), trail, quiet]);
    return useCollapsedOverflow(true, true, { left: [leftEntry.unit], right: [rightA.unit, rightB.unit] }, refs, { auto: true, forceChip: false, maxWing: 100 });
  });
  assert.equal(state.fitting, false);
  assert.equal(state.shelved.size, 0);
  assert.deepEqual(stats, { renders: 1, setStates: 0 });
});

test("usePillOverflow and useCollapsedOverflow still enter fitting on real overflow and return to NONE once items fit", () => {
  const pill = createOverflowHooks();
  const pillEntries = [fitUnit("pulse", 9), fitUnit("plugin-a", 150), fitUnit("plugin-b", 180)];
  const bar = new FakeElement({ classes: ["island__collapsed"], width: 520, style: { columnGap: "8px", paddingLeft: "14px", paddingRight: "14px" } });
  const barRef = { current: bar };
  const renderPill = (list) => pill.run((current) => {
    const shelved = current?.shelved ?? new Set();
    const open = new FakeElement({ classes: ["island__open-button"], style: { paddingLeft: "8px" }, children: [new FakeElement({ left: 8, width: 180, text: "待办" })] });
    const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 12 });
    const shown = list.filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode());
    const chip = shelved.size > 0 ? [new FakeElement({ classes: ["island__more-chip"], width: 28 })] : [];
    bar.setChildren([shown[0], open, ...shown.slice(1), ...chip, quiet]);
    return pill.usePillOverflow(true, true, list.map((e) => e.unit), barRef, { auto: true, keepChip: false, hasText: true, cap: 520 });
  });
  const overflowed = renderPill(pillEntries);
  assert.equal(overflowed.fitting, true);
  assert.deepEqual([...overflowed.shelved], ["plugin-b"]);
  const pillRecovered = renderPill(pillEntries.slice(0, 2));
  assert.equal(pillRecovered.fitting, false);
  assert.equal(pillRecovered.shelved.size, 0);

  const notch = createOverflowHooks();
  let clockWidth = 44;
  const leftEntry = fitUnit("pulse", 9);
  const clocks = ["c1", "c2", "c3", "c4", "c5"].map((id) => ({
    unit: { key: id, ids: [id], movable: true },
    makeNode: () => fitUnit(id, clockWidth).makeNode(),
  }));
  const notchBar = new FakeElement({ classes: ["island__collapsed"] });
  const left = new FakeElement({ width: 100, style: { columnGap: "6px", paddingLeft: "4px", paddingRight: "4px" } });
  const right = new FakeElement({ width: 100, style: { columnGap: "6px", paddingLeft: "4px", paddingRight: "4px" } });
  notchBar.setChildren([left, right]);
  const refs = { left: { current: left }, right: { current: right } };
  const renderNotch = (rightList) => notch.run((current) => {
    const shelved = current?.shelved ?? new Set();
    const moved = current?.moved ?? new Set();
    const stayRight = rightList.filter((e) => !moved.has(e.unit.key) && !shelved.has(e.unit.key));
    const movedLeft = rightList.filter((e) => moved.has(e.unit.key) && !shelved.has(e.unit.key));
    left.setChildren([leftEntry, ...movedLeft].filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode()));
    right.setChildren([...stayRight.map((e) => e.makeNode()), new FakeElement({ classes: ["island__quiet-button"], width: 10 })]);
    return notch.useCollapsedOverflow(true, true, { left: [leftEntry.unit], right: rightList.map((e) => e.unit) }, refs, { auto: true, forceChip: false, maxWing: 100 });
  });
  const notchFit = renderNotch(clocks);
  assert.equal(notchFit.fitting, true);
  assert.equal(notchFit.moved.has("c1"), true);
  assert.equal(notchFit.shelved.size > 0, true);
  clockWidth = 10;
  const recovered = renderNotch(clocks.slice(0, 1));
  assert.equal(recovered.fitting, false);
  assert.equal(recovered.shelved.size, 0);
  assert.equal(recovered.moved.size, 0);
});

test("usePillOverflow packs against widest capacity before hold settles and respects quiet-button scrollWidth near cap", () => {
  const { usePillOverflow, notchOverflow, run } = createOverflowHooks();
  const entries = [fitUnit("pulse", 9), fitUnit("plugin-keep", 140), fitUnit("plugin-long", 300)];
  const narrowBar = new FakeElement({ classes: ["island__collapsed"], width: 340, style: { columnGap: "8px", paddingLeft: "18px", paddingRight: "18px" } });
  const narrowRef = { current: narrowBar };
  const initialOverflow = run((current) => {
    const shelved = current?.shelved ?? new Set();
    const open = new FakeElement({ classes: ["island__open-button"], style: { paddingLeft: "8px" }, children: [new FakeElement({ left: 8, width: 180, text: "待办" })] });
    const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 12, scrollWidth: 18 });
    const shown = entries.filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode());
    const chip = shelved.size > 0 ? [new FakeElement({ classes: ["island__more-chip"], width: 28 })] : [];
    narrowBar.setChildren([shown[0], open, ...shown.slice(1), ...chip, quiet]);
    return usePillOverflow(true, true, entries.map((e) => e.unit), narrowRef, { auto: true, keepChip: false, hasText: true, cap: 520 });
  });
  assert.equal(initialOverflow.fitting, true);
  assert.deepEqual([...initialOverflow.shelved], ["plugin-long"]);

  const nearHook = createOverflowHooks();
  const capBar = new FakeElement({ classes: ["island__collapsed"], width: 520, style: { columnGap: "8px", paddingLeft: "18px", paddingRight: "18px" } });
  const pulse = fitUnit("pulse", 9);
  const open = new FakeElement({ classes: ["island__open-button"], style: { paddingLeft: "8px" }, children: [new FakeElement({ left: 8, width: 260, text: "整理下周的发布说明与回归测试详细核对清单" })] });
  const quiet = new FakeElement({ classes: ["island__quiet-button"], width: 12, scrollWidth: 18 });
  capBar.setChildren([pulse.makeNode(), open, quiet]);
  const existingCost = notchOverflow.flexBoxes(capBar.children.filter((c) => !notchOverflow.isOpenButton(c)))
    .reduce((sum, box) => sum + notchOverflow.boxWidth(box) + 8, 0);
  const nearCapWidth = Math.floor(520 - (18 + 18 + 8 + 160 + existingCost) - 8 - 6);
  const nearEntries = [pulse, fitUnit("near-cap", nearCapWidth), fitUnit("empty-1", 0), fitUnit("empty-2", 0)];
  const capRef = { current: capBar };
  const nearState = nearHook.run((current) => {
    const shelved = current?.shelved ?? new Set();
    const shown = nearEntries.filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode());
    capBar.setChildren([shown[0], open, ...shown.slice(1), quiet]);
    return nearHook.usePillOverflow(true, true, nearEntries.map((e) => e.unit), capRef, { auto: true, keepChip: false, hasText: true, cap: 520 });
  });
  assert.equal(nearState.fitting, false);
  assert.equal(nearState.shelved.size, 0);
});

const runPillWithText = (entries, textNode) => {
  const { usePillOverflow, stats, run } = createOverflowHooks();
  const bar = new FakeElement({ classes: ["island__collapsed"], width: 520, style: { columnGap: "8px", paddingLeft: "14px", paddingRight: "14px" } });
  const state = run((current) => {
    const shelved = current?.shelved ?? new Set();
    const open = new FakeElement({ classes: ["island__open-button"], left: 209, width: 120, style: { paddingLeft: "8px" }, children: [textNode] });
    const shown = entries.filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode());
    const chip = shelved.size > 0 ? [new FakeElement({ classes: ["island__more-chip"], width: 28 })] : [];
    bar.setChildren([shown[0], open, ...shown.slice(1), ...chip, new FakeElement({ classes: ["island__quiet-button"], width: 12 })]);
    return usePillOverflow(true, true, entries.map((e) => e.unit), { current: bar }, { auto: true, keepChip: false, hasText: true, cap: 520 });
  });
  return { state, stats };
};

test("usePillOverflow measures centered short lyric width by actual content span when .island__lyric--center is present", () => {
  const lyric = new FakeElement({ classes: ["island__lyric", "island__lyric--center"], left: 320, width: 70, children: [{ nodeType: 3, textContent: "时光止步岁月停留", left: 320, right: 390 }] });
  const { state, stats } = runPillWithText([fitUnit("pulse", 9), fitUnit("plugin-a", 170), fitUnit("plugin-b", 170)], lyric);
  assert.deepEqual([state.fitting, state.shelved.size], [false, 0]);
  assert.deepEqual(stats, { renders: 1, setStates: 0 });
});

test("usePillOverflow keeps right-minus-start width for non-centered text with leading spacing", () => {
  const task = () => new FakeElement({ classes: ["island__active-task"], left: 257, width: 70, text: "剩余3个待办" });
  assert.equal(runPillWithText([fitUnit("pulse", 9), fitUnit("plugin", 330)], task()).state.fitting, false);
  assert.deepEqual([...runPillWithText([fitUnit("pulse", 9), fitUnit("plugin", 331)], task()).state.shelved], ["plugin"]);
});
