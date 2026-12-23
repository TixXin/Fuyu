import assert from "node:assert/strict";
import test from "node:test";
import { advanceHoverSpring, hoverNearness, islandHoverShape } from "../../../src/desktop/ui/lib/theme/islandHover.ts";
import {
  resolvePageCollapseMode,
  shouldAllowBlankCollapse,
  shouldCollapseOnBlur,
  shouldCollapseOnLeave,
  shouldShowCollapseButton,
  staysOpenWhenIdle,
} from "../../../src/desktop/ui/windows/island/hoverCollapse.ts";
import {
  hasCollapseHoldForPage,
  resetCollapseHolds,
  setCollapseHold,
  subscribeCollapseHold,
} from "../../../src/desktop/ui/lib/island-collapse-hold/store.ts";
import { collapseModeForTrigger } from "../../../src/desktop/ui/lib/settings/collapseModeForTrigger.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { normalizeTranslationSettings } from "../../../src/desktop/ui/lib/ai-services/storage.ts";

test("the hover effect defaults to bouncing on touch, and users who turned the open motion off keep a still island", () => {
  assert.equal(normalizeSettings({}).islandHover, "bounce");
  assert.equal(normalizeSettings({ islandHover: "wobble" }).islandHover, "bounce");
  assert.equal(normalizeSettings({ islandHover: "near" }).islandHover, "near");
  assert.equal(normalizeSettings({ islandMotion: "none" }).islandHover, "none");
  assert.equal(normalizeSettings({ islandMotion: "none", islandHover: "bold" }).islandHover, "bold");
  assert.equal(normalizeSettings({ islandHover: "touch" }).islandHover, "touch");
});

test("swell nearby grows as the pointer approaches; on touch only grows on the island", () => {
  const near = islandHoverShape("near");
  const touch = islandHoverShape("touch");
  assert.ok(near && touch);
  assert.equal(islandHoverShape("none"), null);
  assert.equal(hoverNearness(0, near.range), 1);
  assert.ok(hoverNearness(near.range / 2, near.range) > 0);
  assert.equal(hoverNearness(near.range, near.range), 0);
  assert.equal(hoverNearness(0, touch.range), 1);
  assert.equal(hoverNearness(1, touch.range), 0);
});

test("bounce on touch grows only on the island, overshoots a little and settles within half a second", () => {
  const bounce = islandHoverShape("bounce");
  assert.ok(bounce);
  assert.equal(hoverNearness(1, bounce.range), 0);
  const spring = { value: 0, velocity: 0 };
  let peak = 0;
  for (let i = 0; i < 30; i++) {
    advanceHoverSpring(spring, 1, 1 / 60, bounce.response, bounce.damping);
    peak = Math.max(peak, spring.value);
  }
  assert.ok(peak > 1.05 && peak < 1.25, String(peak));
  assert.ok(Math.abs(spring.value - 1) < 0.03, String(spring.value));
});

test("bounce strength changes how far bounce on touch overshoots and leaves the other hover effects as they were", () => {
  const peakOf = (shape) => {
    const spring = { value: 0, velocity: 0 };
    let peak = 0;
    for (let i = 0; i < 60; i++) {
      advanceHoverSpring(spring, 1, 1 / 60, shape.response, shape.damping);
      peak = Math.max(peak, spring.value);
    }
    return peak;
  };
  const subtle = peakOf(islandHoverShape("bounce", "subtle"));
  const regular = peakOf(islandHoverShape("bounce", "regular"));
  const bouncy = peakOf(islandHoverShape("bounce", "bouncy"));
  assert.ok(subtle > 1 && subtle < regular && regular < bouncy && bouncy < 1.35, `${subtle} ${regular} ${bouncy}`);
  assert.equal(islandHoverShape("bounce"), islandHoverShape("bounce", "regular"));
  assert.equal(islandHoverShape("bounce", "bouncy"), islandHoverShape("bounce", "bouncy"));
  for (const hover of ["near", "subtle", "bold", "drop", "touch"]) assert.deepEqual(islandHoverShape(hover, "bouncy"), islandHoverShape(hover));
  assert.equal(islandHoverShape("none", "bouncy"), null);
});

test("the default critically damped hover never overshoots", () => {
  const near = islandHoverShape("near");
  const spring = { value: 0, velocity: 0 };
  for (let i = 0; i < 120; i++) {
    advanceHoverSpring(spring, 1, 1 / 60, near.response, near.damping);
    assert.ok(spring.value <= 1.0001);
  }
});

test("hover haptic defaults off with light strength and rejects unknown strengths (G3)", () => {
  const defaults = normalizeSettings({});
  assert.equal(defaults.hoverHaptic, false);
  assert.equal(defaults.hoverHapticStrength, "light");
  assert.equal(normalizeSettings({ hoverHaptic: true, hoverHapticStrength: "medium" }).hoverHaptic, true);
  assert.equal(normalizeSettings({ hoverHaptic: true, hoverHapticStrength: "medium" }).hoverHapticStrength, "medium");
  assert.equal(normalizeSettings({ hoverHaptic: true, hoverHapticStrength: "strong" }).hoverHapticStrength, "strong");
  assert.equal(normalizeSettings({ hoverHaptic: "yes", hoverHapticStrength: "heavy" }).hoverHaptic, false);
  assert.equal(normalizeSettings({ hoverHaptic: true, hoverHapticStrength: "heavy" }).hoverHapticStrength, "light");
});

test("hover leave does not collapse an open popup notice even when hover-expand is on", () => {
  assert.equal(shouldCollapseOnLeave({ expandTrigger: "hover", clickCollapseOnLeave: false, openedByHover: false, quiet: false, hasOpenPopup: false }), true);
  assert.equal(shouldCollapseOnLeave({ expandTrigger: "hover", clickCollapseOnLeave: true, openedByHover: true, quiet: false, hasOpenPopup: true }), false);
  assert.equal(shouldCollapseOnLeave({ expandTrigger: "click", clickCollapseOnLeave: true, openedByHover: false, quiet: false, hasOpenPopup: false }), true);
  assert.equal(shouldCollapseOnLeave({ expandTrigger: "hover", clickCollapseOnLeave: false, openedByHover: false, quiet: true, hasOpenPopup: false }), false);
});

test("legacy expandTrigger and clickCollapseOnLeave derive collapseMode without changing upgrade behavior", () => {
  assert.equal(normalizeSettings({}).collapseMode, "outside");
  assert.equal(normalizeSettings({ expandTrigger: "hover" }).collapseMode, "leave");
  assert.equal(normalizeSettings({ expandTrigger: "click", clickCollapseOnLeave: false }).collapseMode, "outside");
  assert.equal(normalizeSettings({ expandTrigger: "click", clickCollapseOnLeave: true }).collapseMode, "leave");
  assert.equal(normalizeSettings({ expandTrigger: "preview", clickCollapseOnLeave: false }).collapseMode, "outside");
  assert.equal(normalizeSettings({ expandTrigger: "preview", clickCollapseOnLeave: true }).collapseMode, "leave");
  assert.equal(normalizeSettings({ expandTrigger: "hover", collapseMode: "manual" }).collapseMode, "manual");
  assert.equal(normalizeSettings({ expandTrigger: "click", collapseMode: "leave" }).collapseMode, "leave");
  assert.equal(normalizeSettings({ expandTrigger: "click", collapseMode: "bogus" }).collapseMode, "outside");
  assert.deepEqual(
    normalizeSettings({ pageCollapseModes: { translation: "manual", todos: "outside", bad: "auto", "": "leave" } }).pageCollapseModes,
    { translation: "manual", todos: "outside" },
  );
  assert.equal(normalizeTranslationSettings({}).keepOpenWithContent, false);
  assert.equal(normalizeTranslationSettings({ keepOpenWithContent: true }).keepOpenWithContent, true);
  assert.equal(normalizeTranslationSettings({ keepOpenWithContent: "yes" }).keepOpenWithContent, false);
});

test("collapseMode, per-page overrides, and holdOpen govern leave, blur, blank click, and collapse button visibility", () => {
  const overrides = { translation: "manual", todos: "outside", music: "leave" };
  assert.equal(resolvePageCollapseMode("leave", overrides, "translation"), "manual");
  assert.equal(resolvePageCollapseMode("leave", overrides, "todos"), "outside");
  assert.equal(resolvePageCollapseMode("manual", overrides, "music"), "leave");
  assert.equal(resolvePageCollapseMode("outside", overrides, "calendar"), "outside");

  assert.equal(shouldCollapseOnLeave({ collapseMode: "leave", pageCollapseModes: overrides, page: "calendar", openedByHover: false, quiet: false, hasOpenPopup: false }), true);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "outside", pageCollapseModes: overrides, page: "calendar", openedByHover: true, quiet: false, hasOpenPopup: false }), true);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "outside", pageCollapseModes: overrides, page: "calendar", openedByHover: false, quiet: false, hasOpenPopup: false }), false);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "outside", pageCollapseModes: overrides, page: "calendar", openedByHover: false, quiet: false, hasOpenPopup: false, islandFocused: false }), true);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "outside", pageCollapseModes: overrides, page: "calendar", openedByHover: false, quiet: false, hasOpenPopup: false, islandFocused: true }), false);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "manual", pageCollapseModes: overrides, page: "calendar", openedByHover: false, quiet: false, hasOpenPopup: false, islandFocused: false }), false);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "manual", pageCollapseModes: overrides, page: "calendar", openedByHover: true, quiet: false, hasOpenPopup: false }), false);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "leave", pageCollapseModes: overrides, page: "todos", openedByHover: true, quiet: false, hasOpenPopup: false }), true);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "leave", pageCollapseModes: overrides, page: "todos", openedByHover: false, quiet: false, hasOpenPopup: false }), false);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "manual", pageCollapseModes: overrides, page: "music", openedByHover: false, quiet: false, hasOpenPopup: false }), true);
  assert.equal(shouldCollapseOnLeave({ collapseMode: "leave", pageCollapseModes: {}, page: "translation", openedByHover: false, quiet: false, hasOpenPopup: false, holdOpen: true }), false);

  assert.equal(shouldCollapseOnBlur({ expanded: true, collapseMode: "leave", pageCollapseModes: {}, page: "calendar" }), true);
  assert.equal(shouldCollapseOnBlur({ expanded: true, collapseMode: "outside", pageCollapseModes: {}, page: "calendar" }), true);
  assert.equal(shouldCollapseOnBlur({ expanded: true, collapseMode: "manual", pageCollapseModes: {}, page: "calendar" }), false);
  assert.equal(shouldCollapseOnBlur({ expanded: true, collapseMode: "leave", pageCollapseModes: overrides, page: "translation" }), false);
  assert.equal(shouldCollapseOnBlur({ expanded: true, collapseMode: "manual", pageCollapseModes: overrides, page: "music" }), true);
  assert.equal(shouldCollapseOnBlur({ expanded: true, collapseMode: "outside", pageCollapseModes: {}, page: "translation", holdOpen: true }), false);
  assert.equal(shouldCollapseOnBlur({ expanded: false, collapseMode: "leave", pageCollapseModes: {}, page: "calendar" }), false);

  assert.equal(shouldShowCollapseButton({ collapseMode: "leave", pageCollapseModes: {}, page: "calendar" }), false);
  assert.equal(shouldShowCollapseButton({ collapseMode: "outside", pageCollapseModes: {}, page: "calendar" }), false);
  assert.equal(shouldShowCollapseButton({ collapseMode: "manual", pageCollapseModes: {}, page: "calendar" }), true);
  assert.equal(shouldShowCollapseButton({ collapseMode: "leave", pageCollapseModes: overrides, page: "translation" }), true);
  assert.equal(shouldShowCollapseButton({ collapseMode: "leave", pageCollapseModes: {}, page: "translation", holdOpen: true }), true);

  assert.equal(staysOpenWhenIdle({ expanded: true, collapseMode: "leave", pageCollapseModes: {}, page: "calendar" }), false);
  assert.equal(staysOpenWhenIdle({ expanded: true, collapseMode: "outside", pageCollapseModes: {}, page: "calendar" }), false);
  assert.equal(staysOpenWhenIdle({ expanded: true, collapseMode: "manual", pageCollapseModes: {}, page: "calendar" }), true);
  assert.equal(staysOpenWhenIdle({ expanded: true, collapseMode: "leave", pageCollapseModes: overrides, page: "translation" }), true);
  assert.equal(staysOpenWhenIdle({ expanded: true, collapseMode: "manual", pageCollapseModes: overrides, page: "music" }), false);
  assert.equal(staysOpenWhenIdle({ expanded: true, collapseMode: "leave", pageCollapseModes: {}, page: "translation", holdOpen: true }), true);
  assert.equal(staysOpenWhenIdle({ expanded: false, collapseMode: "manual", pageCollapseModes: {}, page: "calendar", holdOpen: true }), false);

  assert.equal(shouldAllowBlankCollapse({ collapseMode: "leave", pageCollapseModes: {}, page: "calendar" }), true);
  assert.equal(shouldAllowBlankCollapse({ collapseMode: "outside", pageCollapseModes: {}, page: "calendar" }), true);
  assert.equal(shouldAllowBlankCollapse({ collapseMode: "manual", pageCollapseModes: {}, page: "calendar" }), false);
  assert.equal(shouldAllowBlankCollapse({ collapseMode: "leave", pageCollapseModes: overrides, page: "translation" }), false);
});

test("collapse hold store scopes holds to their page and releases cleanly when cleared", () => {
  resetCollapseHolds();
  let calls = 0;
  const unsub = subscribeCollapseHold(() => { calls += 1; });
  try {
    assert.equal(hasCollapseHoldForPage("translation"), false);
    setCollapseHold("translation.content", "translation", true);
    assert.equal(calls, 1);
    assert.equal(hasCollapseHoldForPage("translation"), true);
    assert.equal(hasCollapseHoldForPage("todos"), false);
    setCollapseHold("translation.content", "translation", false);
    assert.equal(calls, 2);
    assert.equal(hasCollapseHoldForPage("translation"), false);
  } finally {
    unsub();
    resetCollapseHolds();
  }
});

test("switching the expand trigger keeps the collapse behavior each trigger had before collapse modes existed", () => {
  assert.equal(collapseModeForTrigger("outside", "click", "hover"), "leave");
  assert.equal(collapseModeForTrigger("leave", "hover", "click"), "outside");
  assert.equal(collapseModeForTrigger("leave", "hover", "preview"), "outside");
  assert.equal(collapseModeForTrigger("leave", "click", "preview"), "leave");
  assert.equal(collapseModeForTrigger("outside", "preview", "click"), "outside");
  assert.equal(collapseModeForTrigger("manual", "click", "hover"), "manual");
  assert.equal(collapseModeForTrigger("manual", "hover", "click"), "manual");
  assert.equal(collapseModeForTrigger("leave", "hover", "hover"), "leave");
});
