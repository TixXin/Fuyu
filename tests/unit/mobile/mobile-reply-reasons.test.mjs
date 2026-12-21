import assert from "node:assert/strict";
import { test } from "node:test";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { replyReasonZh } from "../../../src/mobile/src/i18n/replyReasonZh.ts";
import { replyReasonEn } from "../../../src/mobile/src/i18n/replyReasonEn.ts";
import { isScreenLockedCaps, isUnlockSensitiveCaps, resolveReplyAvailability } from "../../../src/mobile/src/ui/session/replyState.ts";
import { REPLY_MODES, replyCaps, replyRefusal } from "../../../scripts/mobile/fake-desktop/reply.mjs";
import { forwardEvents, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";

const ABOUT_CURRENT = { methods: ["control.capabilities", "control.sendPrompt", "surfaces.list"] };
const FORBIDDEN_TERMS = /\b(IDE|CLI|RPC|AX|SSH|L1|L2|L3)\b|control\.capabilities|control\.sendPrompt|desktop\.lock/;

test("every reason code maps to a clear block with action and both Chinese and English copy", () => {
  const cases = [
    [{ canSendPrompt: false, reasonCode: "DESKTOP_CONTROL_NOT_GRANTED" }, "control-off", "recheck"],
    [{ canSendPrompt: false, needsDesktopControl: true }, "control-off", "recheck"],
    [{ canSendPrompt: false, needsUnlock: true, needsDesktopControl: true, reasonCode: "DESKTOP_CONTROL_NOT_GRANTED" }, "control-off", "recheck"],
    [{ canSendPrompt: false, reasonCode: "UNSUPPORTED" }, "unsupported", "open-desktop"],
    [{ canSendPrompt: false, reasonCode: "NO_ACCESSIBILITY" }, "accessibility", "recheck"],
    [{ canSendPrompt: false, reasonCode: "NO_AUTOMATION" }, "automation", "recheck"],
    [{ canSendPrompt: false, reasonCode: "NEEDS_IDE_EXTENSION" }, "ide-extension", "recheck"],
    [{ canSendPrompt: false, reasonCode: "NO_CONTROL_CHANNEL" }, "no-channel", "recheck"],
    [{ canSendPrompt: false, reasonCode: "DESKTOP_TOO_OLD" }, "old-desktop", "open-computers"],
    [{ canSendPrompt: false, reasonCode: "UNKNOWN_METHOD" }, "old-desktop", "open-computers"],
  ];

  for (const [caps, expectedKind, expectedAction] of cases) {
    const result = resolveReplyAvailability({ online: true, working: false, caps, about: ABOUT_CURRENT });
    assert.equal(result.canCompose, false, expectedKind);
    assert.equal(result.screenLocked, false, expectedKind);
    assert.equal(result.block?.kind, expectedKind);
    assert.equal(result.block?.action?.kind, expectedAction);
    assert.ok(result.block?.bodyKey, expectedKind);
    assert.ok(zh[result.block.titleKey] && en[result.block.titleKey], result.block.titleKey);
    assert.ok(zh[result.block.bodyKey] && en[result.block.bodyKey], result.block.bodyKey);
    assert.ok(zh[result.block.action.labelKey] && en[result.block.action.labelKey], result.block.action.labelKey);
    assert.ok(zh[result.block.action.hintKey] && en[result.block.action.hintKey], result.block.action.hintKey);
  }
});

test("old desktops without reasonCode fall back to the original single-line notice", () => {
  for (const caps of [
    { canSendPrompt: false, needsUnlock: false },
    { canSendPrompt: false, needsUnlock: true },
    { canSendPrompt: false, reasonCode: "FUTURE_UNKNOWN_CODE" },
  ]) {
    const result = resolveReplyAvailability({ online: true, working: false, caps, about: ABOUT_CURRENT });
    assert.equal(result.canCompose, false);
    assert.equal(result.screenLocked, false);
    assert.deepEqual(result.block, { kind: "legacy-cannot-reply", titleKey: "sessionCannotReply" });
  }
});

test("outdated desktop methods or RPC errors report old-desktop cleanly", () => {
  const fromAbout = resolveReplyAvailability({ online: true, working: false, caps: null, about: { methods: ["desktop.about"] } });
  assert.equal(fromAbout.canCompose, false);
  assert.equal(fromAbout.block?.kind, "old-desktop");
  assert.equal(fromAbout.block?.action?.kind, "open-computers");

  const fromError = resolveReplyAvailability({ online: true, working: false, caps: null, capsError: "UNKNOWN_METHOD", about: ABOUT_CURRENT });
  assert.equal(fromError.canCompose, false);
  assert.equal(fromError.block?.kind, "old-desktop");

  const inDemo = resolveReplyAvailability({ online: true, working: false, caps: { canSendPrompt: false, reasonCode: "DESKTOP_TOO_OLD" }, demo: true });
  assert.equal(inDemo.block?.action?.kind, "recheck");

  const unsupportedWithoutSurfaces = resolveReplyAvailability({ online: true, working: false, caps: { canSendPrompt: false, reasonCode: "UNSUPPORTED" }, about: { methods: ["control.sendPrompt"] } });
  assert.equal(unsupportedWithoutSurfaces.block?.action?.kind, "recheck");
});

test("screen lock keeps composer enabled for both new and legacy desktops, while offline stays composable", () => {
  const newLocked = { canSendPrompt: true, needsUnlock: true, bringsToFront: true, reasonCode: "SCREEN_LOCKED" };
  const legacyLocked = { canSendPrompt: true, needsUnlock: true, bringsToFront: true };
  const l3LockedOnly = { canSendPrompt: false, needsUnlock: true, reasonCode: "SCREEN_LOCKED" };

  for (const caps of [newLocked, legacyLocked, l3LockedOnly]) {
    assert.equal(isScreenLockedCaps(caps), true);
    assert.equal(isUnlockSensitiveCaps(caps), true);
    const result = resolveReplyAvailability({ online: true, working: false, caps, about: ABOUT_CURRENT });
    assert.equal(result.canCompose, true);
    assert.equal(result.screenLocked, true);
    assert.equal(result.block, null);
  }

  assert.equal(isScreenLockedCaps({ canSendPrompt: false, needsUnlock: true }), false);
  assert.equal(isScreenLockedCaps({ canSendPrompt: true, needsUnlock: false }), false);
  assert.equal(isUnlockSensitiveCaps({ canSendPrompt: true, bringsToFront: true, needsUnlock: false }), true);

  const offline = resolveReplyAvailability({ online: false, working: false, caps: null, about: null });
  assert.deepEqual(offline, { canCompose: true, screenLocked: false, block: null });
});

test("new user-facing copy contains no protocol names, method names, or English abbreviations", () => {
  assert.deepEqual(Object.keys(replyReasonEn).sort(), Object.keys(replyReasonZh).sort());
  for (const [key, value] of [...Object.entries(replyReasonZh), ...Object.entries(replyReasonEn)]) {
    assert.ok(value.trim().length > 0, key);
    assert.equal(FORBIDDEN_TERMS.test(value), false, `${key}: ${value}`);
  }
});

test("fake-desktop covers every reply reason mode and omits reasonCode in old scenario", () => {
  for (const mode of ["desktop-off", "unsupported", "accessibility", "automation", "extension", "no-channel", "locked", "old-desktop", "legacy-off", "terminal", "antigravity", "agy-cli"]) {
    assert.ok(REPLY_MODES.includes(mode), mode);
  }
  assert.equal(replyCaps({ mode: "desktop-off" }, false).reasonCode, "DESKTOP_CONTROL_NOT_GRANTED");
  assert.equal(replyCaps({ mode: "unsupported" }, false).reasonCode, "UNSUPPORTED");
  assert.equal(replyCaps({ mode: "accessibility" }, false).reasonCode, "NO_ACCESSIBILITY");
  assert.equal(replyCaps({ mode: "automation" }, false).reasonCode, "NO_AUTOMATION");
  assert.equal(replyCaps({ mode: "extension" }, false).reasonCode, "NEEDS_IDE_EXTENSION");
  assert.equal(replyCaps({ mode: "no-channel" }, false).reasonCode, "NO_CONTROL_CHANNEL");
  assert.equal(replyCaps({ mode: "locked" }, false).reasonCode, "SCREEN_LOCKED");
  assert.equal(replyCaps({ mode: "old-desktop" }, false).reasonCode, "DESKTOP_TOO_OLD");
  assert.equal(replyCaps({ mode: "legacy-off" }, false).reasonCode, undefined);
  assert.equal(replyCaps({ mode: "unsupported" }, false, { oldScenario: true }).reasonCode, undefined);
  assert.equal(replyRefusal({ mode: "locked" }, { allowForegroundFallback: true }).errorCode, "SCREEN_LOCKED");

  const terminal = replyCaps({ mode: "terminal" }, false);
  assert.equal(terminal.controlTier, "L2");
  assert.equal(terminal.adapterId, "fuyu.terminal");
  assert.equal(terminal.bringsToFront, true);
  assert.equal(terminal.canSteer, true);
  assert.equal(replyRefusal({ mode: "terminal" }, { allowForegroundFallback: false }).errorCode, "FOREGROUND_NOT_ALLOWED");
  assert.equal(replyRefusal({ mode: "terminal" }, { allowForegroundFallback: true }), null);

  const antigravity = replyCaps({ mode: "antigravity" }, false);
  assert.equal(antigravity.controlTier, "L2");
  assert.equal(antigravity.adapterId, "fuyu.antigravity-desktop");
  assert.equal(antigravity.bringsToFront, true);
  assert.equal(antigravity.canSteer, undefined);
  assert.equal(replyRefusal({ mode: "antigravity" }, { allowForegroundFallback: false }).errorCode, "FOREGROUND_NOT_ALLOWED");
  assert.equal(replyRefusal({ mode: "antigravity" }, { allowForegroundFallback: true }), null);

  const agyCli = replyCaps({ mode: "agy-cli" }, false);
  assert.equal(agyCli.controlTier, "L1");
  assert.equal(agyCli.channel, "agy-cli");
  assert.deepEqual(agyCli.effortOptions, ["none", "low", "medium", "high", "xhigh", "max"]);
  assert.deepEqual(agyCli.permissionModes, ["default", "acceptEdits", "plan"]);
  assert.equal(replyRefusal({ mode: "agy-cli" }, {}), null);
});

test("mobile-bridge forwards system-context lock events as desktop.lock and works without context service", () => {
  let lockListener = null;
  const emitted = [];
  const noop = () => () => undefined;
  const services = {
    agents: { on: noop },
    approvals: { on: noop },
    todos: { on: noop },
    appearance: { on: noop },
    transcript: { on: noop },
    context: {
      on: (event, listener) => {
        if (event === "lock") lockListener = listener;
        return () => undefined;
      },
    },
  };
  const fanout = new TranscriptFanout(services);
  forwardEvents(services, { emit: async (name, data) => void emitted.push([name, data]) }, fanout);
  assert.ok(lockListener);
  lockListener({ locked: true });
  lockListener({ locked: false });
  assert.deepEqual(emitted, [["desktop.lock", { locked: true }], ["desktop.lock", { locked: false }]]);

  const withoutContext = { ...services, context: undefined };
  assert.doesNotThrow(() => forwardEvents(withoutContext, { emit: async () => undefined }, fanout));
});
