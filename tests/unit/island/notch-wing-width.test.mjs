import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import * as collapsedFitStoreModule from "../../../src/desktop/ui/windows/island/collapsedFitStore.ts";
import * as collapsedOverflowModule from "../../../src/desktop/ui/windows/island/collapsedOverflow.ts";
import * as settingsLimitsModule from "../../../src/desktop/ui/lib/settings/settingsLimits.ts";

class FakeElement {
  constructor({ tag = "span", classes = [], attrs = {}, width = 0, style = {}, children = [] } = {}) {
    this.tag = tag;
    this.classSet = new Set(classes);
    this.attrs = new Map(Object.entries(attrs));
    this.offsetWidth = width;
    this.clientWidth = width;
    this.scrollWidth = width;
    this.style = { columnGap: "0px", paddingLeft: "0px", paddingRight: "0px", ...style };
    this.parent = null;
    this.setChildren(children);
  }
  setChildren(children) {
    this.children = children;
    for (const child of children) child.parent = this;
  }
  get firstElementChild() { return this.children[0] ?? null; }
  get classList() { return { contains: (name) => this.classSet.has(name) }; }
  hasAttribute(name) { return this.attrs.has(name); }
  getAttribute(name) { return this.attrs.get(name) ?? null; }
  getBoundingClientRect() { return { left: 0, right: this.offsetWidth, width: this.offsetWidth, height: 20 }; }
  getClientRects() { return this.attrs.has("data-bar-unit") ? [] : [this.getBoundingClientRect()]; }
  matches(selector) {
    return selector.split(",").some((part) => {
      const s = part.trim();
      if (s.startsWith(".")) return this.classSet.has(s.slice(1));
      if (s.startsWith("[") && s.endsWith("]")) return this.hasAttribute(s.slice(1, -1));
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

function createHarness() {
  const slots = [];
  let cursor = 0;
  let dirty = false;
  let layouts = [];
  let effects = [];
  let reportedWing = null;
  const react = {
    useState(initial) {
      const index = cursor++;
      if (!(index in slots)) slots[index] = typeof initial === "function" ? initial() : initial;
      return [slots[index], (next) => {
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
  const fit = collapsedFitStoreModule.createCollapsedFit();
  const code = ts.transpileModule(readFileSync(new URL("../../../src/desktop/ui/windows/island/useCollapsedOverflow.ts", import.meta.url), "utf8"), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
  }).outputText;
  const exports = {};
  const modules = {
    react,
    "./collapsedFitStore": { ...collapsedFitStoreModule, collapsedFit: fit },
    "./collapsedOverflow": collapsedOverflowModule,
    "./notch": { NOTCH_WING: 56, reportNotchWing: (wing) => { reportedWing = wing; } },
    "../../lib/settings/settingsLimits": settingsLimitsModule,
  };
  runInNewContext(code, {
    exports,
    require: (id) => modules[id],
    window: { setTimeout: () => 1, clearTimeout: () => {} },
    performance: { now: () => 1000 },
    getComputedStyle: (el) => el.style,
    Element: FakeElement,
    HTMLElement: FakeElement,
  });
  const run = (renderOnce) => {
    let value;
    let depth = 0;
    do {
      if (++depth > 50) throw new Error("Maximum update depth exceeded");
      dirty = false;
      cursor = 0;
      layouts = [];
      effects = [];
      value = renderOnce(value);
      for (const fn of layouts) fn();
    } while (dirty);
    for (const fn of effects) fn();
    return value;
  };
  return { useCollapsedOverflow: exports.useCollapsedOverflow, fit, getReportedWing: () => reportedWing, run };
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

test("useCollapsedOverflow keeps automatic anti-squeeze capped at 170 when notchWingMax is default, and honors manual widths above 170", () => {
  const { useCollapsedOverflow, fit, getReportedWing, run } = createHarness();
  const stock = fitUnit("stock-bar", 114);
  const weather = fitUnit("weather", 46);
  const rightA = fitUnit("usage", 110);
  const rightB = fitUnit("mail", 50);
  const bar = new FakeElement({ classes: ["island__collapsed"], style: { paddingLeft: "12px", paddingRight: "12px" } });
  const left = new FakeElement({ width: 100, style: { columnGap: "8px", paddingRight: "8px" } });
  const right = new FakeElement({ width: 100, style: { columnGap: "8px", paddingLeft: "8px" } });
  bar.setChildren([left, right]);
  const refs = { left: { current: left }, right: { current: right } };

  const renderAt = (maxWing) => run((current) => {
    const shelved = current?.shelved ?? new Set();
    left.setChildren([stock, weather].filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode()));
    right.setChildren([rightA, rightB].filter((e) => !shelved.has(e.unit.key)).map((e) => e.makeNode()));
    return useCollapsedOverflow(
      true,
      true,
      { left: [stock.unit, weather.unit], right: [rightA.unit, rightB.unit] },
      refs,
      { auto: true, forceChip: false, maxWing },
    );
  });

  const atDefault = renderAt(100);
  assert.equal(atDefault.fitting, true);
  assert.equal(atDefault.wing, settingsLimitsModule.AUTO_NOTCH_WING_MAX);
  assert.equal(getReportedWing(), settingsLimitsModule.AUTO_NOTCH_WING_MAX);
  assert.equal(atDefault.shelved.has("weather"), true);

  const atWide = renderAt(220);
  assert.equal(atWide.fitting, true);
  assert.equal(atWide.wing, null);
  assert.equal(atWide.shelved.size, 0);

  const atVeryWide = renderAt(500);
  assert.equal(atVeryWide.fitting, true);
  assert.equal(atVeryWide.shelved.size, 0);
  assert.ok(fit.total() >= 500, `expected hold width >= 500, got ${fit.total()}`);
});
