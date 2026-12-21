import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { MOTION_SLOW_MS } from "../../../src/desktop/ui/lib/theme/motionTokens.ts";
import {
  INITIAL_NOTICE_PULSE_STATE,
  NOTICE_PULSE_CYCLES,
  NOTICE_PULSE_MS,
  expireNoticePulse,
  initialNoticePulse,
  noticePulseSignal,
  reconcileNoticePulse,
  shouldTriggerNoticePulse,
} from "../../../src/desktop/ui/windows/island/noticePulse.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";

test("noticePulse timing derives directly from MOTION_SLOW_MS for a dual-flash cycle", () => {
  assert.equal(NOTICE_PULSE_CYCLES, 2);
  assert.equal(NOTICE_PULSE_MS, MOTION_SLOW_MS * 2);
});

test("noticePulseSignal prioritizes preview, alert, then message glow and carries source color", () => {
  assert.deepEqual(
    noticePulseSignal({
      previewKey: "qq:101",
      alertId: "agents.waiting",
      glow: { color: "#12b7f5", reason: "messages.qq" },
    }),
    { signature: "preview:qq:101", color: "#12b7f5" },
  );
  assert.deepEqual(
    noticePulseSignal({
      previewKey: null,
      alertId: "agents.waiting",
      glow: { color: "#ffb340", reason: "agents.waiting" },
    }),
    { signature: "alert:agents.waiting", color: "#ffb340" },
  );
  assert.deepEqual(
    noticePulseSignal({
      previewKey: null,
      alertId: null,
      glow: { color: "#07c160", reason: "messages.wechat" },
    }),
    { signature: "glow:messages.wechat:#07c160", color: "#07c160" },
  );
  assert.equal(
    noticePulseSignal({
      previewKey: null,
      alertId: null,
      glow: { color: "#ff0000", reason: "music.playing" },
    }),
    null,
  );
});

test("shouldTriggerNoticePulse fires once per new notice signature and does not repeat on identical state", () => {
  const first = { signature: "preview:qq:1", color: "#12b7f5" };
  const second = { signature: "preview:qq:2", color: "#12b7f5" };
  assert.equal(shouldTriggerNoticePulse(null, first), true);
  assert.equal(shouldTriggerNoticePulse(first.signature, first), false);
  assert.equal(shouldTriggerNoticePulse(first.signature, second), true);
  assert.equal(shouldTriggerNoticePulse(second.signature, null), false);
});

test("NoticeRimPulse.css uses motion tokens, fills both ends to stay transparent after finishing, and honors prefers-reduced-motion", () => {
  const css = readFileSync(new URL("../../../src/desktop/ui/windows/island/NoticeRimPulse.css", import.meta.url), "utf8");
  assert.match(css, /var\(--motion-slow\)/);
  assert.match(css, /var\(--motion-ease-out\)/);
  assert.match(css, /islandNoticeEdgeFlash[\s\S]*?\b2\s+both\b/);
  assert.match(css, /islandNoticeWaveSweep[\s\S]*?\b2\s+both\b/);
  assert.doesNotMatch(css, /islandNoticeEdgeFlash[\s\S]*?\bbackwards\b/);
  assert.match(css, /@media \(prefers-reduced-motion: reduce\)/);
  assert.doesNotMatch(css, /cubic-bezier\(/);
  assert.doesNotMatch(css, /will-change/);
});

test("reconcileNoticePulse updates color without restarting or breaking expiration, and preserves signature across disable/enable", () => {
  const first = { signature: "preview:qq:1", color: "#12b7f5" };
  const started = reconcileNoticePulse(INITIAL_NOTICE_PULSE_STATE, {
    enabled: true,
    signal: first,
    staticOnly: false,
  });
  assert.equal(started.id, 1);
  assert.equal(started.active, true);
  assert.equal(started.color, "#12b7f5");

  const recolored = reconcileNoticePulse(started, {
    enabled: true,
    signal: { signature: "preview:qq:1", color: "#ff9f43" },
    staticOnly: false,
  });
  assert.equal(recolored.id, 1);
  assert.equal(recolored.active, true);
  assert.equal(recolored.color, "#ff9f43");

  const finished = expireNoticePulse(recolored, 1);
  assert.equal(finished.active, false);
  assert.equal(finished.lastSignature, "preview:qq:1");

  const expanded = reconcileNoticePulse(finished, {
    enabled: false,
    signal: null,
    staticOnly: false,
  });
  assert.equal(expanded.active, false);
  assert.equal(expanded.lastSignature, "preview:qq:1");

  const collapsedSame = reconcileNoticePulse(expanded, {
    enabled: true,
    signal: first,
    staticOnly: false,
  });
  assert.equal(collapsedSame.id, 1);
  assert.equal(collapsedSame.active, false);

  const collapsedDifferent = reconcileNoticePulse(expanded, {
    enabled: true,
    signal: { signature: "preview:qq:2", color: "#12b7f5" },
    staticOnly: false,
  });
  assert.equal(collapsedDifferent.id, 2);
  assert.equal(collapsedDifferent.active, true);

  const interrupted = reconcileNoticePulse(collapsedDifferent, {
    enabled: false,
    signal: null,
    staticOnly: false,
  });
  assert.equal(interrupted.active, false);
  assert.equal(interrupted.lastSignature, "preview:qq:2");

  const collapsedAfterInterrupt = reconcileNoticePulse(interrupted, {
    enabled: true,
    signal: { signature: "preview:qq:2", color: "#12b7f5" },
    staticOnly: false,
  });
  assert.equal(collapsedAfterInterrupt.id, 2);
  assert.equal(collapsedAfterInterrupt.active, false);

  const cleared = reconcileNoticePulse(collapsedAfterInterrupt, {
    enabled: true,
    signal: null,
    staticOnly: false,
  });
  assert.equal(cleared.lastSignature, null);

  const sameAfterClear = reconcileNoticePulse(cleared, {
    enabled: true,
    signal: { signature: "preview:qq:2", color: "#12b7f5" },
    staticOnly: false,
  });
  assert.equal(sameAfterClear.id, 2);
  assert.equal(sameAfterClear.active, false);

  const nextMessage = reconcileNoticePulse(sameAfterClear, {
    enabled: true,
    signal: { signature: "preview:qq:3", color: "#12b7f5" },
    staticOnly: false,
  });
  assert.equal(nextMessage.id, 3);
  assert.equal(nextMessage.active, true);
});

test("a preview that drops out and comes back keeps quiet, so a flapping notice does not flash the rim again", () => {
  const preview = { signature: "preview:plugin:weather-1", color: "#12b7f5" };
  let state = reconcileNoticePulse(INITIAL_NOTICE_PULSE_STATE, { enabled: true, signal: preview, staticOnly: false });
  assert.equal(state.id, 1);
  state = expireNoticePulse(state, 1);
  for (let round = 0; round < 10; round += 1) {
    state = reconcileNoticePulse(state, { enabled: true, signal: null, staticOnly: false });
    state = reconcileNoticePulse(state, { enabled: true, signal: preview, staticOnly: false });
  }
  assert.equal(state.id, 1);
  assert.equal(state.active, false);
  assert.equal(state.lastSignature, preview.signature);
});

test("alerts reuse their id for every occurrence, so an alert that clears and comes back still flashes", () => {
  const alert = { signature: "alert:caps-lock", color: null };
  let state = reconcileNoticePulse(INITIAL_NOTICE_PULSE_STATE, { enabled: true, signal: alert, staticOnly: false });
  state = reconcileNoticePulse(expireNoticePulse(state, 1), { enabled: true, signal: null, staticOnly: false });
  state = reconcileNoticePulse(state, { enabled: true, signal: alert, staticOnly: false });
  assert.equal(state.id, 2);
  assert.equal(state.active, true);
});

test("a remounted rim treats the preview already on screen as seen", () => {
  const state = reconcileNoticePulse(initialNoticePulse("preview:qq:9"), { enabled: true, signal: null, staticOnly: false });
  const back = reconcileNoticePulse(state, { enabled: true, signal: { signature: "preview:qq:9", color: null }, staticOnly: false });
  assert.equal(back.active, false);
  assert.equal(back.id, 0);
});

test("the notice glow is on for new and old settings and stays off once switched off", () => {
  assert.equal(normalizeSettings({}).noticePulse, true);
  assert.equal(normalizeSettings({ noticePulse: "off" }).noticePulse, true);
  assert.equal(normalizeSettings({ noticePulse: false }).noticePulse, false);
});
