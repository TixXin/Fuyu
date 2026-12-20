import assert from "node:assert/strict";
import { test } from "node:test";
import { activityKey, changeKey, createAgentsFeed } from "../../../src/desktop/ui/features/agent-status/host/agentsFeed.mjs";

test("agentsFeed ignores activityKind-only changes on changed event and emits activity only when subscribed", async () => {
  let state = {
    sessions: [{ key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", phase: "running", light: "working", activityKind: "reading" }],
    others: [],
  };
  const changed = [];
  const activity = [];
  const pending = [];

  const feed = createAgentsFeed({
    read: async () => state,
    emit: (event) => changed.push(event),
    emitActivity: (event) => activity.push(event),
    schedule: (fn) => {
      const task = { fn, cancelled: false };
      pending.push(task);
      return () => { task.cancelled = true; };
    },
  });

  const flush = async () => {
    const next = pending.shift();
    if (next && !next.cancelled) await next.fn();
  };

  assert.equal(
    changeKey({ sessions: [{ key: "c:1", phase: "running", light: "working", activityKind: "reading" }], others: [] }),
    changeKey({ sessions: [{ key: "c:1", phase: "running", light: "working", activityKind: "running" }], others: [] }),
  );
  assert.notEqual(
    activityKey({ sessions: [{ key: "c:1", phase: "running", light: "working", activityKind: "reading" }] }),
    activityKey({ sessions: [{ key: "c:1", phase: "running", light: "working", activityKind: "running" }] }),
  );

  feed.setActive(true);
  feed.signal();
  await flush();
  assert.equal(changed.length, 1);
  assert.equal(activity.length, 0);

  state = {
    sessions: [{ key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", phase: "running", light: "working", activityKind: "running" }],
    others: [],
  };
  feed.signal();
  await flush();
  assert.equal(changed.length, 1);
  assert.equal(activity.length, 0);

  feed.setActivityActive(true);
  feed.signal();
  await flush();
  assert.equal(changed.length, 1);
  assert.equal(activity.length, 1);

  state = {
    sessions: [{ key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", phase: "running", light: "working", activityKind: "editing" }],
    others: [],
  };
  feed.signal();
  await flush();
  assert.equal(changed.length, 1);
  assert.equal(activity.length, 2);

  feed.stop();
});
