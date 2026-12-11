import assert from "node:assert/strict";
import { test } from "node:test";
import { blockDiff, diffBlocks, patchLines, toolCounts } from "../../../src/mobile/src/ui/session/diffView.ts";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";
import { primaryAction } from "../../../src/mobile/src/ui/session/primaryAction.ts";
import { buildTurns, durationParts } from "../../../src/mobile/src/ui/session/turns.ts";

const user = (id, text, timestamp) => ({ id, seq: Number(id.replace(/\D/g, "")), role: "user", blocks: [{ kind: "text", text }], ...(timestamp ? { timestamp } : {}) });
const said = (id, blocks, timestamp) => ({ id, seq: Number(id.replace(/\D/g, "")), role: "assistant", blocks, ...(timestamp ? { timestamp } : {}) });
const results = (id, blocks) => ({ id, seq: Number(id.replace(/\D/g, "")), role: "user", blocks });
const use = (callId, name, input, extra = {}) => ({ kind: "toolUse", callId, name, input: JSON.stringify(input), ...extra });
const done = (callId, extra = {}) => ({ kind: "toolResult", callId, output: "ok", isError: false, truncated: false, ...extra });
const shape = (rows) => rows.map((row) => (row.kind === "message" ? `${row.message.role}:${row.message.blocks.map((block) => block.kind).join("+")}` : row.kind));

const turn = [
  user("m1", "fix it", 1_000),
  said("m2", [{ kind: "thinking", summary: "look" }, { kind: "text", text: "Reading first." }, use("c1", "Read", { file_path: "/a/resize.rs" })], 2_000),
  results("m3", [done("c1")]),
  said("m4", [use("c2", "Edit", { file_path: "/a/resize.rs", old_string: "a", new_string: "b\nc" })], 3_000),
  results("m5", [done("c2", { added: 5, removed: 1 })]),
  said("m6", [{ kind: "text", text: "Fixed." }], 135_000),
];

test("a finished turn folds thinking, tools and in-between text into one group, then the answer, then the change card", () => {
  const rows = buildTurns(pairTools(turn), false);
  assert.deepEqual(shape(rows), ["user:text", "work", "assistant:text", "changes"]);
  const group = rows[1];
  assert.deepEqual(group.steps.map((step) => step.kind), ["thinking", "text", "tool", "tool"]);
  assert.equal(group.tools, 2);
  assert.equal(group.live, false);
  assert.deepEqual(durationParts(group.startedAt, group.endedAt), { minutes: 0, seconds: 2 });
  assert.deepEqual(rows[3].files.map((file) => [file.path, file.added, file.removed]), [["/a/resize.rs", 5, 1]]);
});

test("only the last turn is live while the agent works, and a live group has no change card yet", () => {
  const second = [...turn, user("m7", "also portrait"), said("m8", [use("c3", "Bash", { command: "cargo test" })])];
  const rows = buildTurns(pairTools(second), true);
  const groups = rows.filter((row) => row.kind === "work");
  assert.deepEqual(groups.map((group) => group.live), [false, true]);
  assert.equal(rows.filter((row) => row.kind === "changes").length, 1);
});

test("a call still waiting for its result keeps the last group live even before the session reports working", () => {
  const rows = buildTurns(pairTools([user("m1", "go"), said("m2", [use("c1", "Bash", { command: "ls" })])]), false);
  assert.equal(rows[1].live, true);
  const stale = buildTurns(pairTools([user("m1", "go"), said("m2", [use("c1", "Bash", { command: "ls" })]), user("m3", "next"), said("m4", [{ kind: "text", text: "hi" }])]), false);
  assert.equal(stale.find((row) => row.kind === "work").live, false);
});

test("a turn without tool calls stays a plain conversation", () => {
  assert.deepEqual(shape(buildTurns(pairTools([user("m1", "hi"), said("m2", [{ kind: "text", text: "hello" }])]), false)), ["user:text", "assistant:text"]);
});

test("failed edits do not count as changed files, and the same file adds up across edits", () => {
  const rows = buildTurns(
    pairTools([
      user("m1", "go"),
      said("m2", [use("c1", "Edit", { file_path: "/a/x.ts", old_string: "a", new_string: "b" }), use("c2", "Edit", { file_path: "/a/x.ts", old_string: "c", new_string: "d\ne" }), use("c3", "Write", { file_path: "/a/y.ts", content: "z" })]),
      results("m3", [done("c1"), done("c2"), { ...done("c3"), isError: true }]),
      said("m4", [{ kind: "text", text: "ok" }]),
    ]),
    false,
  );
  const changes = rows.find((row) => row.kind === "changes");
  assert.deepEqual(changes.files.map((file) => [file.path, file.added, file.removed, file.edits.length]), [["/a/x.ts", 3, 2, 2]]);
});

test("Codex patches count lines from the patch and name the file from the structured edit", () => {
  const patch = "*** Begin Patch\n*** Update File: docs/a.md\n@@\n-old\n+new\n+more\n context\n*** End Patch";
  const block = { kind: "tool", name: "apply_patch", input: "*** Begin Patch", edit: { path: "docs/a.md", patch } };
  assert.deepEqual(toolCounts(block), { added: 2, removed: 1 });
  assert.deepEqual(patchLines(patch).map((line) => line.sign), ["-", "+", "+", " "]);
  const rows = buildTurns(pairTools([user("m1", "go"), said("m2", [{ kind: "toolUse", callId: "p1", name: "apply_patch", input: "*** Begin Patch", edit: { path: "docs/a.md", patch } }]), results("m3", [done("p1")]), said("m4", [{ kind: "text", text: "ok" }])]), false);
  assert.equal(rows.find((row) => row.kind === "changes").files[0].path, "docs/a.md");
});

test("counts the computer sends win over guessing from the input", () => {
  const block = { kind: "tool", name: "Edit", input: JSON.stringify({ file_path: "a", old_string: "x", new_string: "y" }), result: done("c", { added: 9, removed: 4 }) };
  assert.deepEqual(toolCounts(block), { added: 9, removed: 4 });
  assert.deepEqual(blockDiff({ input: undefined, edit: { path: "a", oldText: "x", newText: "y\nz" } }), [
    { sign: "-", line: "x" },
    { sign: "+", line: "y" },
    { sign: "+", line: "z" },
  ]);
});

test("the five-slot bar shows both sides whenever both happened", () => {
  assert.deepEqual(diffBlocks(0, 0), [" ", " ", " ", " ", " "]);
  assert.deepEqual(diffBlocks(100, 1), ["+", "+", "+", "+", "-"]);
  assert.deepEqual(diffBlocks(1, 100), ["+", "-", "-", "-", "-"]);
  assert.deepEqual(diffBlocks(3, 0), ["+", "+", "+", "+", "+"]);
});

test("durations need both ends in order", () => {
  assert.equal(durationParts(undefined, 5), null);
  assert.equal(durationParts(10, 5), null);
  assert.deepEqual(durationParts(0, 134_999), { minutes: 2, seconds: 14 });
});

test("the composer button: send, send after this turn, stop, voice or nothing", () => {
  const base = { hasText: false, working: false, canStop: false, canVoice: false, locked: false };
  assert.equal(primaryAction({ ...base, hasText: true }), "send");
  assert.equal(primaryAction({ ...base, hasText: true, working: true, canStop: true }), "queue");
  assert.equal(primaryAction({ ...base, working: true, canStop: true }), "stop");
  assert.equal(primaryAction({ ...base, working: true }), "idle");
  assert.equal(primaryAction({ ...base, canVoice: true }), "voice");
  assert.equal(primaryAction({ ...base }), "idle");
  assert.equal(primaryAction({ ...base, hasText: true, locked: true }), "idle");
});
