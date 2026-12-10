import assert from "node:assert/strict";
import test from "node:test";
import { catchUp, lastSeq, mergeMessages } from "../../../src/mobile/src/core/transcriptSync.ts";

const ref = { provider: "claude", sessionId: "s1" };

function desktop(count) {
  const all = Array.from({ length: count }, (_, index) => ({ id: `m${index + 1}`, seq: index + 1 }));
  const calls = [];
  const request = async (params) => {
    calls.push(params);
    if (params.cursor === undefined) {
      const taken = all.slice(Math.max(0, all.length - params.limit));
      return { messages: taken, nextCursor: taken.length ? String(taken.at(-1).seq) : null, hasMore: all.length > params.limit };
    }
    const after = Number(params.cursor);
    const newer = all.filter((message) => message.seq > after);
    const taken = newer.slice(0, params.limit);
    return { messages: taken, nextCursor: String(taken.length ? taken.at(-1).seq : after), hasMore: newer.length > params.limit };
  };
  return { request, calls };
}

test("a first load takes the newest page and says whether older messages exist", async () => {
  const { request, calls } = desktop(120);
  const result = await catchUp(request, ref, null);
  assert.equal(result.messages.length, 80);
  assert.equal(result.messages[0].seq, 41);
  assert.equal(result.cursor, "120");
  assert.equal(result.hasMore, true);
  assert.equal(result.complete, true);
  assert.deepEqual(calls, [{ ...ref, limit: 80 }]);
});

test("after a reconnect every message past the last one seen is fetched, page by page", async () => {
  const { request, calls } = desktop(530);
  const result = await catchUp(request, ref, 100);
  assert.equal(result.messages.length, 430);
  assert.equal(result.messages[0].seq, 101);
  assert.equal(result.messages.at(-1).seq, 530);
  assert.equal(result.cursor, "530");
  assert.equal(result.complete, true);
  assert.deepEqual(
    calls.map((call) => call.cursor),
    ["100", "300", "500"],
  );
});

test("nothing new keeps the cursor where it was", async () => {
  const { request } = desktop(50);
  const result = await catchUp(request, ref, 50);
  assert.deepEqual(result.messages, []);
  assert.equal(result.cursor, "50");
  assert.equal(result.complete, true);
});

test("a gap too long to page through is reported as incomplete", async () => {
  const { request, calls } = desktop(2600);
  const result = await catchUp(request, ref, 1);
  assert.equal(result.complete, false);
  assert.equal(calls.length, 10);
});

test("merging keeps one copy of each message in seq order", () => {
  const merged = mergeMessages(
    [
      { id: "b", seq: 2 },
      { id: "a", seq: 1 },
    ],
    [
      { id: "c", seq: 3 },
      { id: "b", seq: 2, edited: true },
    ],
  );
  assert.deepEqual(
    merged.map((message) => message.id),
    ["a", "b", "c"],
  );
  assert.equal(merged[1].edited, true);
  assert.equal(lastSeq(merged), 3);
  assert.equal(lastSeq([]), null);
  assert.equal(lastSeq(null), null);
});
