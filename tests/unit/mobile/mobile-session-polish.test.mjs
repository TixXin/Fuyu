import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import {
  formatSessionSubtitle,
  hasFreshTailMessage,
  isOutdatedMethodError,
  latestMessageSeq,
  nextStopGuard,
  resolveEarlierFooterState,
  resolveSessionBodyState,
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

test("L-21: loading earlier messages does not trigger fresh blue dot, only new tail messages do", () => {
  const initial = [{ seq: 151 }, { seq: 152 }, { seq: 200 }];
  const withEarlier = [{ seq: 1 }, { seq: 50 }, ...initial];
  const withNewTail = [...withEarlier, { seq: 201 }];

  const firstLatest = latestMessageSeq(initial);
  const afterEarlier = latestMessageSeq(withEarlier);
  const afterTail = latestMessageSeq(withNewTail);

  assert.equal(firstLatest, 200);
  assert.equal(afterEarlier, 200);
  assert.equal(afterTail, 201);
  assert.equal(latestMessageSeq([]), null);
  assert.equal(latestMessageSeq(null), null);

  assert.equal(hasFreshTailMessage(null, firstLatest, true), false);
  assert.equal(hasFreshTailMessage(firstLatest, afterEarlier, true), false);
  assert.equal(hasFreshTailMessage(afterEarlier, afterTail, true), true);
  assert.equal(hasFreshTailMessage(afterEarlier, afterTail, false), false);
});

test("L-08 + L-56: session body state matrix across idle/working and loading, empty, error, offline, outdated, and cached messages", () => {
  const modernAbout = { methods: ["transcript.tail", "control.interrupt"] };
  const oldAbout = { methods: ["agents.sessions"] };
  const cached = [{ id: "m1" }];

  const matrix = [
    {
      name: "loading (online, messages=null)",
      input: { link: "online", messages: null, problem: null, loadingTimedOut: false, about: modernAbout },
      idle: "loading",
      working: "loading",
    },
    {
      name: "connecting (messages=null)",
      input: { link: "connecting", messages: null, problem: null, loadingTimedOut: false, about: modernAbout },
      idle: "connecting",
      working: "connecting",
    },
    {
      name: "loading timeout (online, messages=null)",
      input: { link: "online", messages: null, problem: null, loadingTimedOut: true, about: modernAbout },
      idle: "timeout",
      working: "timeout",
    },
    {
      name: "connecting timeout (messages=null)",
      input: { link: "connecting", messages: null, problem: null, loadingTimedOut: true, about: modernAbout },
      idle: "timeout",
      working: "timeout",
    },
    {
      name: "empty transcript loaded (online, messages=[])",
      input: { link: "online", messages: [], problem: null, loadingTimedOut: false, about: modernAbout },
      idle: "empty",
      working: "ready",
    },
    {
      name: "first fetch error (online, messages=null, problem=FAILED)",
      input: { link: "online", messages: null, problem: "FAILED", loadingTimedOut: false, about: modernAbout },
      idle: "error",
      working: "error",
    },
    {
      name: "error with zero messages (online, messages=[], problem=FAILED)",
      input: { link: "online", messages: [], problem: "FAILED", loadingTimedOut: false, about: modernAbout },
      idle: "error",
      working: "error",
    },
    {
      name: "no permission (online, messages=null, problem=DENIED)",
      input: { link: "online", messages: null, problem: "DENIED", loadingTimedOut: false, about: modernAbout },
      idle: "no-permission",
      working: "no-permission",
    },
    {
      name: "offline without messages (link=offline, messages=null)",
      input: { link: "offline", messages: null, problem: null, loadingTimedOut: false, about: modernAbout },
      idle: "offline",
      working: "offline",
    },
    {
      name: "offline with empty array (link=offline, messages=[])",
      input: { link: "offline", messages: [], problem: null, loadingTimedOut: false, about: modernAbout },
      idle: "offline",
      working: "offline",
    },
    {
      name: "offline with error (link=idle, messages=null, problem=FAILED)",
      input: { link: "idle", messages: null, problem: "FAILED", loadingTimedOut: false, about: modernAbout },
      idle: "offline",
      working: "offline",
    },
    {
      name: "outdated desktop by about.methods (messages=null)",
      input: { link: "online", messages: null, problem: null, loadingTimedOut: false, about: oldAbout },
      idle: "outdated",
      working: "outdated",
    },
    {
      name: "outdated desktop by error code (messages=null, problem=UNKNOWN_METHOD)",
      input: { link: "online", messages: null, problem: "UNKNOWN_METHOD", loadingTimedOut: false, about: modernAbout },
      idle: "outdated",
      working: "outdated",
    },
    {
      name: "cached messages while online",
      input: { link: "online", messages: cached, problem: null, loadingTimedOut: false, about: modernAbout },
      idle: "ready",
      working: "ready",
    },
    {
      name: "cached messages while offline",
      input: { link: "offline", messages: cached, problem: null, loadingTimedOut: false, about: modernAbout },
      idle: "ready",
      working: "ready",
    },
    {
      name: "cached messages after reconnect error",
      input: { link: "online", messages: cached, problem: "FAILED", loadingTimedOut: false, about: modernAbout },
      idle: "ready",
      working: "ready",
    },
    {
      name: "cached messages on outdated desktop",
      input: { link: "online", messages: cached, problem: "UNKNOWN_METHOD", loadingTimedOut: false, about: oldAbout },
      idle: "ready",
      working: "ready",
    },
  ];

  for (const row of matrix) {
    assert.equal(resolveSessionBodyState({ ...row.input, hasLiveOverlay: false }), row.idle, `${row.name} (idle)`);
    assert.equal(resolveSessionBodyState({ ...row.input, hasLiveOverlay: true }), row.working, `${row.name} (working)`);
  }
});

test("L-58: earlier footer shows button, loading, old-desktop upgrade notice, or none", () => {
  assert.equal(resolveEarlierFooterState({ canLoadEarlier: true, loadingEarlier: false, earlierLimited: false }), "button");
  assert.equal(resolveEarlierFooterState({ canLoadEarlier: true, loadingEarlier: true, earlierLimited: false }), "loading");
  assert.equal(resolveEarlierFooterState({ canLoadEarlier: false, loadingEarlier: true, earlierLimited: true }), "loading");
  assert.equal(resolveEarlierFooterState({ canLoadEarlier: false, loadingEarlier: false, earlierLimited: true }), "old-desktop");
  assert.equal(resolveEarlierFooterState({ canLoadEarlier: false, loadingEarlier: false, earlierLimited: false }), "none");
  assert.match(zh.sessionEarlierOldDesktop, /200/);
  assert.match(zh.sessionEarlierOldDesktop, /升级/);
  assert.match(en.sessionEarlierOldDesktop, /200/);
  assert.match(en.sessionEarlierOldDesktop, /update/i);
});
