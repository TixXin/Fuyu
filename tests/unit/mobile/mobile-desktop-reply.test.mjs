import assert from "node:assert/strict";
import { test } from "node:test";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { replyErrorKey, replyNotice } from "../../../src/mobile/src/ui/session/desktopReply.ts";
import { Outbox } from "../../../src/mobile/src/core/outbox.ts";
import { capabilitiesForPhone, foregroundAllowed } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";

test("a session that brings Claude forward says so, and asks for desktop control when it is off", () => {
  assert.equal(replyNotice({ canSendPrompt: true, bringsToFront: true }), "sessionBringsToFront");
  assert.equal(replyNotice({ canSendPrompt: false, needsDesktopControl: true }), "sessionNeedsDesktopControl");
  assert.equal(replyNotice({ canSendPrompt: true }), null);
  assert.equal(replyNotice(null), null);
});

test("the bridge only lets the phone reply through Claude when desktop control is allowed", () => {
  const caps = { controlTier: "L2", canSendPrompt: true, bringsToFront: true };
  assert.deepEqual(capabilitiesForPhone(caps, true), caps);
  assert.deepEqual(capabilitiesForPhone(caps, false), {
    ...caps,
    canSendPrompt: false,
    needsDesktopControl: true,
    reasonCode: "DESKTOP_CONTROL_NOT_GRANTED",
  });
  const terminal = { controlTier: "L1", canSendPrompt: true };
  assert.equal(capabilitiesForPhone(terminal, false), terminal);
});

test("every desktop refusal code has phone text in both languages", () => {
  for (const code of ["SCREEN_LOCKED", "NO_ACCESSIBILITY", "NO_AUTOMATION", "APP_NOT_RUNNING", "NO_DESKTOP_SESSION", "SESSION_BUSY", "NOT_FRONT", "WRONG_SESSION", "NOT_IN_INPUT", "INPUT_NOT_EMPTY", "PASTE_FAILED", "FOCUS_LOST", "DELIVERY_FAILED", "FOREGROUND_NOT_ALLOWED", "DESKTOP_CONTROL_NOT_GRANTED", "UNSUPPORTED", "PERMISSION_DENIED", "PERMISSION_MODE_NOT_ALLOWED", "NEW_SESSION_NOT_ALLOWED", "DEVICE_NOT_ALLOWED", "TOO_MANY_RUNNING", "BAD_TEXT", "NEEDS_IDE_EXTENSION", "NO_CONTROL_CHANNEL", "DESKTOP_TOO_OLD"]) {
    const key = replyErrorKey(code);
    assert.ok(key, code);
    assert.ok(zh[key] && en[key], code);
  }
  assert.equal(replyErrorKey("SOMETHING_ELSE"), null);
  assert.equal(replyErrorKey(undefined), null);
});

test("a refused message keeps the desktop's code so the phone can explain it, and a retry clears it", async () => {
  const answers = [{ accepted: false, errorCode: "INPUT_NOT_EMPTY", message: "draft" }, { accepted: true }];
  const outbox = new Outbox({ sender: () => async () => answers.shift(), save: () => undefined, newId: () => "m1" });
  const failed = await outbox.submit({ desktopId: "d", provider: "claudeCode", sessionId: "cli-1" }, { text: "hi", allowForegroundFallback: true });
  assert.equal(failed.state, "failed");
  assert.equal(failed.problemCode, "INPUT_NOT_EMPTY");
  assert.equal(failed.params.allowForegroundFallback, true);
  await outbox.retry("m1");
  assert.deepEqual(outbox.entries(), []);
});

test("with desktop control on, an older phone that never asks still reaches Claude; with it off nothing does", async () => {
  let looked = 0;
  const desktop = async () => ((looked += 1), true);
  assert.equal(await foregroundAllowed(false, true, desktop), true);
  assert.equal(await foregroundAllowed(true, true, desktop), true);
  assert.equal(looked, 1);
  assert.equal(await foregroundAllowed(true, false, desktop), false);
  assert.equal(await foregroundAllowed(false, false, desktop), false);
  assert.equal(looked, 1);
  assert.equal(await foregroundAllowed(false, true, async () => false), false);
  assert.equal(await foregroundAllowed(false, true, async () => Promise.reject(new Error("probe failed"))), false);
});
