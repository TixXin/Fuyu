import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { MOTION_SLOW_MS } from "../../../src/desktop/ui/lib/theme/motionTokens.ts";
import {
  NOTICE_PULSE_CYCLES,
  NOTICE_PULSE_MS,
  noticePulseSignal,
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

test("NoticeRimPulse.css uses motion tokens and honors prefers-reduced-motion", () => {
  const css = readFileSync(new URL("../../../src/desktop/ui/windows/island/NoticeRimPulse.css", import.meta.url), "utf8");
  assert.match(css, /var\(--motion-slow\)/);
  assert.match(css, /var\(--motion-ease-out\)/);
  assert.match(css, /@media \(prefers-reduced-motion: reduce\)/);
  assert.doesNotMatch(css, /cubic-bezier\(/);
  assert.doesNotMatch(css, /will-change/);
});

test("the notice glow is on for new and old settings and stays off once switched off", () => {
  assert.equal(normalizeSettings({}).noticePulse, true);
  assert.equal(normalizeSettings({ noticePulse: "off" }).noticePulse, true);
  assert.equal(normalizeSettings({ noticePulse: false }).noticePulse, false);
});
