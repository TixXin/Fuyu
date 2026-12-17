import assert from "node:assert/strict";
import { test } from "node:test";
import { Outbox } from "../../../src/mobile/src/core/outbox.ts";

function harness() {
  const busy = new Set(["d:claudeCode:s1"]);
  const sent = [];
  let next = 0;
  const outbox = new Outbox({
    sender: () => async (params) => {
      sent.push({ text: params.text, steer: params.steer === true });
      return { accepted: true };
    },
    save: () => undefined,
    newId: () => `m${++next}`,
    busy: (desktopId, provider, sessionId) => busy.has(`${desktopId}:${provider}:${sessionId}`),
  });
  const submit = (text, sessionId = "s1") => outbox.submit({ desktopId: "d", provider: "claudeCode", sessionId }, { text });
  return { outbox, busy, sent, submit };
}

test("send now lets a queued message through a busy session with steer, keeping earlier ones in order", async () => {
  const h = harness();
  await h.submit("first");
  await h.submit("second");
  await h.submit("other", "s2");
  assert.deepEqual(h.sent, [{ text: "other", steer: false }]);
  assert.equal(h.outbox.waitsForTurn(h.outbox.entries()[0]), true);

  await h.outbox.steer("m2");
  assert.deepEqual(h.sent.slice(1), [
    { text: "first", steer: true },
    { text: "second", steer: true },
  ]);
  assert.deepEqual(h.outbox.entries(), []);
});

test("send now on an earlier message leaves the later one waiting for the turn", async () => {
  const h = harness();
  await h.submit("first");
  await h.submit("second");
  await h.outbox.steer("m1");
  assert.deepEqual(h.sent, [{ text: "first", steer: true }]);
  assert.deepEqual(h.outbox.entries().map((entry) => [entry.id, entry.state, entry.params.steer]), [["m2", "queued", undefined]]);
});

test("stop and send keeps the message queued, says so when the turn does not stop, and sends once it does", async () => {
  const h = harness();
  await h.submit("after stop");
  h.outbox.markStopping("m1");
  assert.equal(h.outbox.entries()[0].stopping, true);
  h.outbox.stopTimedOut("m1");
  assert.equal(h.outbox.entries()[0].stopping, undefined);
  assert.equal(h.outbox.entries()[0].stopFailed, true);
  assert.deepEqual(h.sent, []);

  h.busy.clear();
  await h.outbox.flush("d");
  assert.deepEqual(h.sent, [{ text: "after stop", steer: false }]);
  h.outbox.stopTimedOut("m1");
  assert.deepEqual(h.outbox.entries(), []);
});
