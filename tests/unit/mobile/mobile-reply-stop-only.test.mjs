import assert from "node:assert/strict";
import test from "node:test";
import { createDraftStore } from "../../../src/mobile/src/ui/session/composerDraft.ts";
import { primaryAction } from "../../../src/mobile/src/ui/session/primaryAction.ts";
import { resolveReplyAvailability } from "../../../src/mobile/src/ui/session/replyState.ts";

const ABOUT = { methods: ["control.sendPrompt", "surfaces.list"] };
const cannotSend = (reasonCode) => ({ canSendPrompt: false, canInterrupt: true, reasonCode });

test("a running session that cannot take a phone message offers stop only, and says why", () => {
  for (const [reasonCode, kind] of [["UNSUPPORTED", "unsupported"], ["NO_ACCESSIBILITY", "accessibility"], ["NO_AUTOMATION", "automation"], ["NO_CONTROL_CHANNEL", "no-channel"]]) {
    const result = resolveReplyAvailability({ online: true, working: true, caps: cannotSend(reasonCode), about: ABOUT });
    assert.equal(result.stopOnly?.kind, kind, reasonCode);
    assert.equal(result.block, null);
  }
});

test("without desktop control or on an old computer a running session is also stop only", () => {
  const off = resolveReplyAvailability({ online: true, working: true, caps: { canSendPrompt: false, canInterrupt: true, reasonCode: "DESKTOP_CONTROL_NOT_GRANTED" }, about: ABOUT });
  assert.equal(off.stopOnly?.kind, "control-off");
  const old = resolveReplyAvailability({ online: true, working: true, caps: { canInterrupt: true }, about: { methods: ["desktop.about"] } });
  assert.equal(old.stopOnly?.kind, "old-desktop");
});

test("a session that can take a message is never stop only", () => {
  assert.equal(resolveReplyAvailability({ online: true, working: true, caps: { canSendPrompt: true, canInterrupt: true }, about: ABOUT }).stopOnly ?? null, null);
  assert.equal(resolveReplyAvailability({ online: true, working: true, caps: null, about: ABOUT }).stopOnly ?? null, null);
});

test("when nothing is running the blocked card still shows and nothing is stop only", () => {
  const result = resolveReplyAvailability({ online: true, working: false, caps: cannotSend("UNSUPPORTED"), about: ABOUT });
  assert.equal(result.block?.kind, "unsupported");
  assert.equal(result.stopOnly ?? null, null);
});

test("stop only never turns into send or queue, even with a leftover draft", () => {
  assert.equal(primaryAction({ hasText: true, working: true, canStop: true, canVoice: true, locked: false, stopOnly: true }), "stop");
  assert.equal(primaryAction({ hasText: true, hasAttachments: true, working: true, canStop: false, canVoice: true, locked: false, stopOnly: true }), "idle");
  assert.equal(primaryAction({ hasText: true, working: true, canStop: true, canVoice: true, locked: false }), "queue");
});

test("a draft survives the input being unmounted and mounted again, per session", () => {
  const drafts = createDraftStore();
  drafts.set("a", "half written");
  drafts.set("b", "other");
  assert.equal(drafts.get("a"), "half written");
  assert.equal(drafts.get("b"), "other");
  assert.equal(drafts.get("c"), "");
  drafts.set("a", "");
  assert.equal(drafts.get("a"), "");
  assert.equal(drafts.size(), 1);
});
