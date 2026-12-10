import assert from "node:assert/strict";
import test from "node:test";
import { resolveCenterUnits } from "../../../src/desktop/ui/windows/island/collapsedCenter.ts";
import { fitTriPill } from "../../../src/desktop/ui/windows/island/collapsedOverflow.ts";
import { resolveCollapsedModeWidth } from "../../../src/desktop/ui/windows/island/layout.ts";

test("resolveCenterUnits keeps center items centered when idle and routes to right wing in notch mode", () => {
  const idle = resolveCenterUnits({
    notch: false,
    hasStrongInterrupt: false,
    hasSummaryText: false,
    conflict: "hide",
    coexistFits: false,
    left: ["l1"],
    center: ["c1", "c2"],
    right: ["r1"],
  });
  assert.deepEqual(idle.centerUnits, ["c1", "c2"]);
  assert.deepEqual(idle.leftUnits, ["l1"]);
  assert.deepEqual(idle.rightUnits, ["r1"]);
  assert.equal(idle.coexist, false);

  const notch = resolveCenterUnits({
    notch: true,
    hasStrongInterrupt: false,
    hasSummaryText: false,
    conflict: "hide",
    coexistFits: true,
    left: ["l1"],
    center: ["c1"],
    right: ["r1"],
  });
  assert.deepEqual(notch.centerUnits, []);
  assert.deepEqual(notch.rightUnits, ["c1", "r1"]);
});

test("resolveCenterUnits applies hide, left, right, and coexist policies on summary text and always hides on strong interrupts", () => {
  const base = {
    notch: false,
    hasStrongInterrupt: false,
    hasSummaryText: true,
    coexistFits: true,
    left: ["l1"],
    center: ["clock"],
    right: ["r1"],
  };
  assert.deepEqual(resolveCenterUnits({ ...base, conflict: "hide" }).centerUnits, []);
  assert.deepEqual(resolveCenterUnits({ ...base, conflict: "left" }).leftUnits, ["l1", "clock"]);
  assert.deepEqual(resolveCenterUnits({ ...base, conflict: "right" }).rightUnits, ["clock", "r1"]);

  const coexist = resolveCenterUnits({ ...base, conflict: "coexist" });
  assert.equal(coexist.coexist, true);
  assert.deepEqual(coexist.centerUnits, ["clock"]);

  const narrowCoexist = resolveCenterUnits({ ...base, conflict: "coexist", coexistFits: false });
  assert.equal(narrowCoexist.coexist, false);
  assert.deepEqual(narrowCoexist.centerUnits, []);
  assert.deepEqual(narrowCoexist.rightUnits, ["clock", "r1"]);

  const interrupt = resolveCenterUnits({ ...base, hasStrongInterrupt: true, conflict: "left" });
  assert.deepEqual(interrupt.leftUnits, ["l1"]);
  assert.deepEqual(interrupt.centerUnits, []);
});

test("fitTriPill shelves wider side wings before dropping centered items", () => {
  const fit = fitTriPill({
    left: [20],
    center: [60],
    right: [40, 80, 90],
    fixedLeft: 18,
    fixedRight: 18,
    capacity: 300,
    gap: 8,
    chipWidth: 28,
  });
  assert.deepEqual(fit.center, [false]);
  assert.equal(fit.chip, true);
  assert.equal(fit.right[2], true);
  assert.equal(fit.left[0], false);
});

test("resolveCollapsedModeWidth computes fixed and strip target widths clamped by cap", () => {
  assert.equal(resolveCollapsedModeWidth({ mode: "auto", fixedWidth: 500, stripPercent: 85, scale: 1, roomWidth: 1440, cap: 1400 }), null);
  assert.equal(resolveCollapsedModeWidth({ mode: "fixed", fixedWidth: 600, stripPercent: 85, scale: 1, roomWidth: 1440, cap: 1400 }), 600);
  assert.equal(resolveCollapsedModeWidth({ mode: "fixed", fixedWidth: 2000, stripPercent: 85, scale: 1, roomWidth: 1440, cap: 1200 }), 1200);
  assert.equal(resolveCollapsedModeWidth({ mode: "strip", fixedWidth: 480, stripPercent: 80, scale: 1, roomWidth: 1500, cap: 1450 }), Math.round((1500 - 4) * 0.8));
  assert.equal(resolveCollapsedModeWidth({ mode: "strip", fixedWidth: 480, stripPercent: 100, scale: 1, roomWidth: 1500, cap: 1450 }), 1450);
});
