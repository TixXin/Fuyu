import assert from "node:assert/strict";
import { test } from "node:test";
import { createPackageHandoffQueue } from "../../../src/desktop/ui/windows/settings/pluginPageHandoffQueue.ts";

test("pull drains the entire pending queue once and serves packages in FIFO order without surfacing stale ones later", async () => {
  let backendQueue = [
    { fileName: "a.fuyu", base64: "QQ==" },
    { fileName: "b.fuyu", base64: "Qg==" },
    { fileName: "c.fuyu", base64: "Qw==" },
  ];
  let takeCalls = 0;
  const handoff = createPackageHandoffQueue(async () => {
    takeCalls += 1;
    const drained = backendQueue;
    backendQueue = [];
    return drained;
  });

  const first = await handoff.pull(String);
  assert.equal(takeCalls, 1);
  assert.equal(backendQueue.length, 0);
  assert.equal(first.error, null);
  assert.equal(first.pkg?.fileName, "a.fuyu");

  const nextB = handoff.consume(first.pkg.seq);
  assert.equal(nextB?.fileName, "b.fuyu");

  backendQueue.push({ fileName: "d.fuyu", base64: "RA==" });
  const whileConfirmingB = await handoff.pull(String);
  assert.equal(backendQueue.length, 0);
  assert.equal(whileConfirmingB.pkg?.fileName, "b.fuyu");

  const nextC = handoff.consume(nextB.seq);
  assert.equal(nextC?.fileName, "c.fuyu");

  const nextD = handoff.consume(nextC.seq);
  assert.equal(nextD?.fileName, "d.fuyu");

  const done = handoff.consume(nextD.seq);
  assert.equal(done, null);
  assert.equal(handoff.peek(), null);
});

test("offer appends without clobbering earlier buffered packages and pull reports backend errors cleanly", async () => {
  const handoff = createPackageHandoffQueue(async () => {
    throw new Error("forbidden");
  });

  const first = handoff.offer("one.fuyu", "MQ==");
  const second = handoff.offer("two.fuyu", "Mg==");
  assert.equal(handoff.peek()?.seq, first.seq);

  const failed = await handoff.pull((err) => `err:${err.message}`);
  assert.equal(failed.error, "err:forbidden");
  assert.equal(failed.pkg?.seq, first.seq);

  assert.equal(handoff.consume(first.seq)?.seq, second.seq);
  assert.equal(handoff.consume(second.seq), null);

  const nullBackend = createPackageHandoffQueue(async () => null);
  const empty = await nullBackend.pull(String);
  assert.deepEqual(empty, { pkg: null, error: null });
});
