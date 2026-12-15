import assert from "node:assert/strict";
import { test } from "node:test";
import { agentsTranscriptV1 } from "@fuyu/plugin-services";
import {
  normalizeSubscribeParams,
  normalizeTailParams,
  normalizeToolOutputParams,
  normalizeUnsubscribeParams,
  provideTranscriptService,
} from "../../../src/desktop/ui/features/agent-status/host/transcriptHost.mjs";

function fakeCtx() {
  const rustCalls = [];
  const rustListeners = new Map();
  const emitted = [];
  const effects = [];
  let providedImpl = null;
  let interestCallback = null;

  const ctx = {
    loader: { entries: () => ["@fuyu/a", "@fuyu/b"].map((id) => ({ options: { id, [Symbol.for("fuyu.plugin-source")]: { source: "builtin" } } })) },
    rust: {
      call: async (method, params) => {
        rustCalls.push({ method, params });
        if (method === "agents.transcript.watch") {
          const count = Array.isArray(params?.subscriptions) ? params.subscriptions.length : 0;
          return { watching: count > 0, subscriptions: count };
        }
        return {
          provider: params.provider,
          sessionId: params.sessionId,
          mode: "full",
          messages: [],
          nextCursor: params.cursor ?? null,
          hasMore: false,
        };
      },
      on: (event, listener) => {
        rustListeners.set(event, listener);
        return () => rustListeners.delete(event);
      },
    },
    services: {
      provide: (def, impl) => {
        assert.equal(def, agentsTranscriptV1);
        providedImpl = impl;
        return {
          emit: (event, data) => emitted.push({ event, data, broadcast: true }),
          emitOwn: (event, data, owner) => emitted.push({ event, data, owner }),
          onInterest: (cb) => {
            interestCallback = cb;
          },
        };
      },
    },
    effect: (fn) => {
      effects.push(fn);
    },
  };

  return {
    ctx,
    rustCalls,
    rustListeners,
    emitted,
    effects,
    getImpl: () => providedImpl,
    setInterest: (events) => interestCallback?.(events),
  };
}

test("normalizeTailParams validates provider, sessionId, limit, and cursor", () => {
  assert.deepEqual(normalizeTailParams({ provider: "claudeCode", sessionId: "abc-1", limit: 20, cursor: "5" }), {
    provider: "claudeCode",
    sessionId: "abc-1",
    limit: 20,
    cursor: "5",
  });
  assert.throws(() => normalizeTailParams({ provider: "claudeCode", sessionId: "../secret" }), { code: "bad-params" });
  assert.throws(() => normalizeTailParams({ provider: "claudeCode", sessionId: "ok", limit: 0 }), { code: "bad-params" });
  assert.throws(() => normalizeTailParams({ provider: "claudeCode", sessionId: "ok", limit: 201 }), { code: "bad-params" });
  assert.throws(() => normalizeTailParams({ provider: "claudeCode", sessionId: "ok", cursor: "abc" }), { code: "bad-params" });
  assert.deepEqual(normalizeTailParams({ provider: "claudeCode", sessionId: "ok", before: "42" }), { provider: "claudeCode", sessionId: "ok", limit: null, cursor: null, before: "42" });
  assert.throws(() => normalizeTailParams({ provider: "claudeCode", sessionId: "ok", before: "-1" }), { code: "bad-params" });
  assert.throws(() => normalizeTailParams({ provider: "claudeCode", sessionId: "ok", before: "4", cursor: "2" }), { code: "bad-params" });
  assert.throws(() => normalizeSubscribeParams({ provider: "", sessionId: "ok" }), { code: "bad-params" });
  assert.throws(() => normalizeUnsubscribeParams({ provider: "codex", sessionId: "a/b" }), { code: "bad-params" });
});

test("provideTranscriptService deduplicates multi-caller subscriptions, pauses without interest, sends events to each subscriber, and cleans up", async () => {
  const harness = fakeCtx();
  provideTranscriptService(harness.ctx);
  const impl = harness.getImpl();

  await impl.subscribe({ provider: "claudeCode", sessionId: "s1", cursor: "10" }, { plugin: "@fuyu/a" });
  await impl.subscribe({ provider: "claudeCode", sessionId: "s1", cursor: "4" }, { plugin: "@fuyu/b" });

  const lastWatch = harness.rustCalls.at(-1);
  assert.equal(lastWatch.method, "agents.transcript.watch");
  assert.deepEqual(lastWatch.params.subscriptions, [{ provider: "claudeCode", sessionId: "s1", cursor: "4" }]);

  harness.setInterest([]);
  assert.deepEqual(harness.rustCalls.at(-1).params.subscriptions, []);

  harness.setInterest(["appended"]);
  assert.deepEqual(harness.rustCalls.at(-1).params.subscriptions, [{ provider: "claudeCode", sessionId: "s1", cursor: "4" }]);

  harness.rustListeners.get("agents.transcript.appended")({
    provider: "claudeCode",
    sessionId: "s1",
    messages: [{ id: "m5", seq: 5, role: "assistant", blocks: [{ kind: "text", text: "hi" }] }],
    nextCursor: "5",
  });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.deepEqual(harness.emitted.map(({ event, owner, data }) => ({ event, owner, nextCursor: data.nextCursor })), [
    { event: "appended", owner: "@fuyu/a", nextCursor: "5" },
    { event: "appended", owner: "@fuyu/b", nextCursor: "5" },
  ]);

  await impl.unsubscribe({ provider: "claudeCode", sessionId: "s1" }, { plugin: "@fuyu/b" });
  assert.deepEqual(harness.rustCalls.at(-1).params.subscriptions, [{ provider: "claudeCode", sessionId: "s1", cursor: "10" }]);

  const cleanup = harness.effects[0]();
  await cleanup();
  assert.deepEqual(harness.rustCalls.at(-1).params.subscriptions, []);
});

test("stream events from Rust reach the subscriber and keep the watch alive on their own", async () => {
  const harness = fakeCtx();
  provideTranscriptService(harness.ctx);
  const impl = harness.getImpl();
  await impl.subscribe({ provider: "claudeCode", sessionId: "s1" }, { plugin: "@fuyu/a" });
  harness.setInterest(["stream"]);
  assert.deepEqual(harness.rustCalls.at(-1).params.subscriptions, [{ provider: "claudeCode", sessionId: "s1" }]);
  harness.rustListeners.get("agents.transcript.stream")({ provider: "claudeCode", sessionId: "s1", streamId: "a", phase: "delta", seq: 1, text: "hi", mode: "replace" });
  harness.rustListeners.get("agents.transcript.stream")("not an object");
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.deepEqual(harness.emitted, [{ event: "stream", owner: "@fuyu/a", data: { provider: "claudeCode", sessionId: "s1", streamId: "a", phase: "delta", seq: 1, text: "hi", mode: "replace" } }]);
  harness.setInterest([]);
  assert.deepEqual(harness.rustCalls.at(-1).params.subscriptions, []);
});

test("toolOutput passes a checked call reference and size to Rust", async () => {
  assert.deepEqual(normalizeToolOutputParams({ provider: "codex", sessionId: "s1", callId: " call_1 " }), { provider: "codex", sessionId: "s1", callId: "call_1" });
  assert.deepEqual(normalizeToolOutputParams({ provider: "codex", sessionId: "s1", callId: "c", maxBytes: 4096 }).maxBytes, 4096);
  for (const bad of [{ provider: "codex", sessionId: "s1" }, { provider: "codex", sessionId: "s1", callId: "c", maxBytes: 0 }, { provider: "codex", sessionId: "s1", callId: "c", maxBytes: 2 * 1024 * 1024 }, { provider: "codex", sessionId: "../x", callId: "c" }, { provider: "codex", sessionId: "s1", callId: "c", extra: 1 }]) {
    assert.throws(() => normalizeToolOutputParams(bad), { code: "bad-params" });
  }
  const harness = fakeCtx();
  provideTranscriptService(harness.ctx);
  await harness.getImpl().toolOutput({ provider: "claudeCode", sessionId: "s1", callId: "toolu_1", maxBytes: 1000 });
  assert.deepEqual(harness.rustCalls.at(-1), { method: "agents.transcript.toolOutput", params: { provider: "claudeCode", sessionId: "s1", callId: "toolu_1", maxBytes: 1000 } });
});
