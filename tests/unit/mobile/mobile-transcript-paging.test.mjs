import assert from "node:assert/strict";
import test from "node:test";
import { fetchEarlier, oldestSeq, supportsEarlierPaging } from "../../../src/mobile/src/core/transcriptSync.ts";

const REF = { provider: "claudeCode", sessionId: "s1" };
const msg = (seq) => ({ id: `m${seq}`, seq });

function desktop(total, { supportsBefore = true } = {}) {
  const calls = [];
  const request = async (params) => {
    calls.push(params);
    const limit = params.limit;
    if (params.before !== undefined && supportsBefore) {
      const upto = Number(params.before) - 1;
      const first = Math.max(1, upto - limit + 1);
      const messages = [];
      for (let seq = first; seq <= upto; seq += 1) messages.push(msg(seq));
      return { messages, nextCursor: null, hasMore: first > 1 };
    }
    const first = Math.max(1, total - limit + 1);
    const messages = [];
    for (let seq = first; seq <= total; seq += 1) messages.push(msg(seq));
    return { messages, nextCursor: String(total), hasMore: first > 1 };
  };
  return { request, calls };
}

test("supportsEarlierPaging reads the features list and tolerates old computers", () => {
  assert.equal(supportsEarlierPaging({ features: ["transcript.stream", "transcript.before"] }), true);
  assert.equal(supportsEarlierPaging({ features: ["transcript.stream"] }), false);
  assert.equal(supportsEarlierPaging({ methods: ["transcript.tail"] }), false);
  assert.equal(supportsEarlierPaging(undefined), false);
  assert.equal(supportsEarlierPaging(null), false);
});

test("oldestSeq finds the smallest seq regardless of order", () => {
  assert.equal(oldestSeq(null), null);
  assert.equal(oldestSeq([]), null);
  assert.equal(oldestSeq([msg(9), msg(4), msg(7)]), 4);
});

test("pages back to the first message with no gap or repeat, then reports nothing more", async () => {
  const { request, calls } = desktop(1000);
  let loaded = Array.from({ length: 80 }, (_, index) => msg(921 + index));
  let turns = 0;
  for (;;) {
    const page = await fetchEarlier(request, REF, loaded, 200);
    turns += 1;
    const known = new Set(loaded.map((item) => item.seq));
    assert.ok(page.messages.every((item) => !known.has(item.seq)));
    loaded = [...page.messages, ...loaded];
    if (!page.hasMore) break;
  }
  assert.equal(turns, 5);
  assert.deepEqual(
    loaded.map((item) => item.seq),
    Array.from({ length: 1000 }, (_, index) => index + 1),
  );
  assert.equal(calls[0].before, "921");
  assert.equal(calls[1].before, "721");
  const done = await fetchEarlier(request, REF, loaded, 200);
  assert.deepEqual(done, { messages: [], hasMore: false });
  assert.equal(calls.length, 5);
});

test("an old computer that ignores before stops the paging instead of looping on the latest page", async () => {
  const { request } = desktop(500, { supportsBefore: false });
  const loaded = Array.from({ length: 80 }, (_, index) => msg(421 + index));
  const page = await fetchEarlier(request, REF, loaded, 200);
  assert.ok(page.messages.every((item) => item.seq < 421));
  const flat = await fetchEarlier(async () => ({ messages: [msg(400), msg(401)], nextCursor: null, hasMore: true }), REF, [msg(300)], 200);
  assert.deepEqual(flat, { messages: [], hasMore: false });
});

test("new messages arriving between pages do not shift what the next page asks for", async () => {
  const first = desktop(300);
  let loaded = Array.from({ length: 80 }, (_, index) => msg(221 + index));
  const page = await fetchEarlier(first.request, REF, loaded, 100);
  loaded = [...page.messages, ...loaded, msg(301), msg(302)];
  const grown = desktop(302);
  const next = await fetchEarlier(grown.request, REF, loaded, 100);
  assert.equal(grown.calls[0].before, "121");
  assert.deepEqual(
    next.messages.map((item) => item.seq),
    Array.from({ length: 100 }, (_, index) => 21 + index),
  );
});

test("nothing is requested for an empty list or a list that already starts at the first message", async () => {
  const { request, calls } = desktop(10);
  assert.deepEqual(await fetchEarlier(request, REF, null), { messages: [], hasMore: false });
  assert.deepEqual(await fetchEarlier(request, REF, []), { messages: [], hasMore: false });
  assert.deepEqual(await fetchEarlier(request, REF, [msg(1), msg(2)]), { messages: [], hasMore: false });
  assert.equal(calls.length, 0);
});
