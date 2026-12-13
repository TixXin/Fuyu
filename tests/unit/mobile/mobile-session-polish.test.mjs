import assert from "node:assert/strict";
import test from "node:test";
import {
  formatSessionSubtitle,
  isOutdatedMethodError,
  nextStopGuard,
  shouldHideStopForOldDesktop,
  STOP_GUARD_MS,
  stopButtonState,
  stopGuardRemaining,
  supportsInterruptMethod,
} from "../../../src/mobile/src/ui/session/sessionControl.ts";

test("L-10: detects outdated desktop stop support from desktop.about methods and error codes", () => {
  assert.equal(supportsInterruptMethod(null), true);
  assert.equal(supportsInterruptMethod({}), true);
  assert.equal(supportsInterruptMethod({ methods: ["agents.sessions", "control.interrupt"] }), true);
  assert.equal(supportsInterruptMethod({ methods: ["agents.sessions", "control.sendPrompt"] }), false);

  assert.equal(
    shouldHideStopForOldDesktop({
      online: true,
      working: true,
      canInterrupt: true,
      about: { methods: ["agents.sessions", "control.sendPrompt"] },
    }),
    true,
  );
  assert.equal(
    shouldHideStopForOldDesktop({
      online: true,
      working: true,
      canInterrupt: true,
      about: { methods: ["agents.sessions", "control.interrupt"] },
    }),
    false,
  );
  assert.equal(
    shouldHideStopForOldDesktop({
      online: false,
      working: true,
      canInterrupt: true,
      about: { methods: ["agents.sessions"] },
    }),
    false,
  );
  assert.equal(
    shouldHideStopForOldDesktop({
      online: true,
      working: false,
      canInterrupt: true,
      about: { methods: ["agents.sessions"] },
    }),
    false,
  );

  assert.equal(isOutdatedMethodError(Object.assign(new Error("unknown"), { code: "UNKNOWN_METHOD" })), true);
  assert.equal(isOutdatedMethodError(Object.assign(new Error("missing"), { code: "METHOD_NOT_FOUND" })), true);
  assert.equal(isOutdatedMethodError(new Error("unknown method control.interrupt")), true);
  assert.equal(isOutdatedMethodError(Object.assign(new Error("boom"), { code: "FAILED" })), false);
});

test("L-18: stop button is guarded for 800ms when switching from send/queue/idle/voice to stop, but not on initial mount", () => {
  assert.equal(STOP_GUARD_MS, 800);
  assert.equal(nextStopGuard(null, "stop", 0, 1000), 0);

  const fromSend = nextStopGuard("send", "stop", 0, 1000);
  assert.equal(fromSend, 1800);
  assert.equal(stopGuardRemaining(fromSend, 1200), 600);
  assert.equal(stopGuardRemaining(fromSend, 1800), 0);

  const fromQueue = nextStopGuard("queue", "stop", 0, 2000);
  assert.equal(fromQueue, 2800);

  const fromIdleAfterSend = nextStopGuard("idle", "stop", 0, 3000);
  assert.equal(fromIdleAfterSend, 3800);

  const fromVoice = nextStopGuard("voice", "stop", 0, 4000);
  assert.equal(fromVoice, 4800);

  assert.equal(nextStopGuard("stop", "stop", fromSend, 1500), fromSend);
  assert.equal(nextStopGuard("stop", "stop", fromSend, 1900), 0);
  assert.equal(nextStopGuard("stop", "send", fromSend, 1200), 0);
});

test("L-19: offline stop button is disabled and muted while guarded stop button is disabled without muting to offline style", () => {
  assert.deepEqual(stopButtonState({ action: "stop", online: false, guarded: false, busy: false }), { disabled: true, muted: true });
  assert.deepEqual(stopButtonState({ action: "stop", online: true, guarded: true, busy: false }), { disabled: true, muted: false });
  assert.deepEqual(stopButtonState({ action: "stop", online: true, guarded: false, busy: true }), { disabled: true, muted: false });
  assert.deepEqual(stopButtonState({ action: "stop", online: true, guarded: false, busy: false }), { disabled: false, muted: false });
  assert.deepEqual(stopButtonState({ action: "send", online: false, guarded: false, busy: false }), { disabled: false, muted: false });
  assert.deepEqual(stopButtonState({ action: "queue", online: false, guarded: false, busy: false }), { disabled: false, muted: false });
  assert.deepEqual(stopButtonState({ action: "idle", online: true, guarded: false, busy: false }), { disabled: true, muted: true });
});

test("L-38: session header subtitle includes project folder and optional remote host or computer name", () => {
  assert.equal(
    formatSessionSubtitle({ agent: "Claude Code", cwd: "/Users/tixxin/Desktop/projects/Fuyu", showComputer: false }),
    "Claude Code · Fuyu",
  );
  assert.equal(
    formatSessionSubtitle({ agent: "Codex", cwd: "C:\\work\\fuyu-app\\", showComputer: false }),
    "Codex · fuyu-app",
  );
  assert.equal(
    formatSessionSubtitle({
      agent: "Claude Code",
      cwd: "/srv/api",
      remoteHost: "devbox",
      computerName: "MacBook Air",
      showComputer: true,
    }),
    "Claude Code · api · devbox · MacBook Air",
  );
  assert.equal(
    formatSessionSubtitle({ agent: "Cursor", cwd: null, computerName: "MacBook Air", showComputer: false }),
    "Cursor",
  );
});
