import assert from "node:assert/strict";
import { test } from "node:test";
import { createSlots, SlotError } from "@fuyu/plugin-base/client/slots";

const View = () => null;
const ids = (list) => list.map((item) => item.id);

test("reserve locks built-in tie order without exposing unadded placeholders", () => {
  const slots = createSlots({ "island.collapsed/v1": {}, "island.notice/v1": {} });
  slots.reserve("island.collapsed/v1", "usage:claudeCode", "claude-usage");
  slots.reserve("island.collapsed/v1", "usage:codex", "claude-usage");
  slots.reserve("island.collapsed/v1", "timer", "timer");
  slots.reserve("island.notice/v1", "voice", "voice-input");
  assert.deepEqual(ids(slots.items("island.collapsed/v1")), []);
  assert.deepEqual(ids(slots.items("island.notice/v1")), []);

  slots.add("island.notice/v1", { id: "pointer-monitor-active", order: 20, component: View });
  slots.add("island.collapsed/v1", { id: "timer", order: 70, component: View }, "timer", { external: false });
  const removeClaude = slots.add("island.collapsed/v1", { id: "usage:claudeCode", order: 70, component: View }, "claude-usage", { external: false });
  slots.add("island.notice/v1", { id: "voice", order: 20, component: View }, "voice-input", { external: false });

  assert.deepEqual(ids(slots.items("island.collapsed/v1")), ["usage:claudeCode", "timer"]);
  assert.deepEqual(ids(slots.items("island.notice/v1")), ["voice", "pointer-monitor-active"]);

  removeClaude();
  assert.deepEqual(ids(slots.items("island.collapsed/v1")), ["timer"]);
  slots.add("island.collapsed/v1", { id: "usage:claudeCode", order: 70, component: View }, "claude-usage", { external: false });
  assert.deepEqual(ids(slots.items("island.collapsed/v1")), ["usage:claudeCode", "timer"]);
});

test("reserve rejects unknown slots and invalid id or owner", () => {
  const slots = createSlots({ "island.collapsed/v1": {} });
  assert.throws(() => slots.reserve("nowhere/v1", "a", "x"), (err) => err instanceof SlotError && err.code === "no-slot");
  assert.throws(() => slots.reserve("island.collapsed/v1", "", "x"), (err) => err instanceof SlotError && err.code === "bad-item");
  assert.throws(() => slots.reserve("island.collapsed/v1", "a", ""), (err) => err instanceof SlotError && err.code === "bad-item");
});
