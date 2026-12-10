import assert from "node:assert/strict";
import test from "node:test";
import { alwaysAllowRule, approvalPreview } from "../../../src/desktop/ui/features/agent-status/approvals/preview.ts";

test("a shell command shows the command and the agent's note", () => {
  assert.deepEqual(approvalPreview({ command: "npm test", description: "Run the tests" }), {
    kind: "command",
    text: "npm test",
    note: "Run the tests",
  });
});

test("a Codex command list is joined into one line", () => {
  assert.equal(approvalPreview({ command: ["git", "status", "--short"] }).text, "git status --short");
  assert.equal(approvalPreview({ CommandLine: "npm test" }).text, "npm test");
});

test("file tools show the path, web tools the address", () => {
  assert.deepEqual(approvalPreview({ file_path: "src/desktop/ui/main.tsx", old_string: "a", new_string: "b" }), {
    kind: "file",
    text: "src/desktop/ui/main.tsx",
    note: null,
  });
  assert.equal(approvalPreview({ url: "https://example.com", prompt: "x" }).kind, "url");
});

test("other input falls back to its JSON, cut short", () => {
  assert.deepEqual(approvalPreview({ server: "s", args: [1] }), { kind: "input", text: '{"server":"s","args":[1]}', note: null });
  const long = approvalPreview({ data: "x".repeat(2000) });
  assert.ok(long.text.length <= 601 && long.text.endsWith("…"));
  assert.equal(approvalPreview(null).text, "null");
});

test("always allow uses the first addRules suggestion", () => {
  const suggestions = [
    { type: "setMode", mode: "acceptEdits" },
    { type: "addRules", rules: [{ toolName: "Bash", ruleContent: "npm test:*" }], behavior: "allow", destination: "localSettings" },
  ];
  assert.equal(alwaysAllowRule(suggestions), "Bash(npm test:*)");
  assert.equal(alwaysAllowRule([{ type: "addRules", rules: [{ toolName: "WebSearch" }] }]), "WebSearch");
  assert.equal(alwaysAllowRule(undefined), null);
  assert.equal(alwaysAllowRule([{ type: "setMode", mode: "plan" }]), null);
});

async function withStorage(entries, body) {
  const values = new Map(entries);
  const previous = globalThis.window;
  globalThis.window = { localStorage: { getItem: (key) => values.get(key) ?? null, setItem: (key, value) => values.set(key, String(value)) } };
  try {
    await body();
  } finally {
    globalThis.window = previous;
  }
}

test("approval settings: on for a new install, off for an island that ran before them, saved settings as saved", async () => {
  const { loadAgentApprovalSettings, normalizeAgentApprovalSettings } = await import("../../../src/desktop/ui/features/agent-status/approvals/storage.ts");
  assert.deepEqual(normalizeAgentApprovalSettings(null), { onIsland: true, whenInFront: true });
  assert.deepEqual(normalizeAgentApprovalSettings({ onIsland: true }), { onIsland: true, whenInFront: false });
  assert.deepEqual(normalizeAgentApprovalSettings({}), { onIsland: false, whenInFront: false });
  await withStorage([], () => assert.deepEqual(loadAgentApprovalSettings(), { onIsland: true, whenInFront: true }));
  await withStorage([["fuyu-settings", "{}"]], () => assert.deepEqual(loadAgentApprovalSettings(), { onIsland: false, whenInFront: false }));
  await withStorage([["fuyu-settings", "{}"], ["fuyu-agent-approval", '{"onIsland":true,"whenInFront":false}']], () =>
    assert.deepEqual(loadAgentApprovalSettings(), { onIsland: true, whenInFront: false }));
});

test("agent sounds: every event for a new install; islands that ran before keep the quieter set", async () => {
  const { DEFAULT_AGENT_SOUND_SETTINGS, loadAgentSoundSettings, normalizeAgentSoundSettings } = await import("../../../src/desktop/ui/features/agent-status/sounds/storage.ts");
  assert.ok(Object.values(DEFAULT_AGENT_SOUND_SETTINGS.events).every(Boolean));
  assert.equal(DEFAULT_AGENT_SOUND_SETTINGS.quietWhenInFront, false);
  const earlier = (settings) => {
    assert.deepEqual([settings.events.start, settings.events.ack, settings.events.idle, settings.events.complete], [false, false, false, true]);
    assert.equal(settings.quietWhenInFront, true);
  };
  earlier(normalizeAgentSoundSettings({ volume: 50 }));
  await withStorage([], () => assert.deepEqual(loadAgentSoundSettings(), DEFAULT_AGENT_SOUND_SETTINGS));
  await withStorage([["fuyu-settings", "{}"]], () => earlier(loadAgentSoundSettings()));
});

test("edits count only the lines that change and keep every diff line for copying", async () => {
  const { diffText, editPreview } = await import("../../../src/desktop/ui/features/agent-status/approvals/editPreview.ts");
  const edit = editPreview({ file_path: "src/a.ts", old_string: "keep\nold 1\nold 2\ntail\n", new_string: "keep\nnew 1\ntail\n" });
  assert.deepEqual(edit, { files: ["src/a.ts"], added: 1, removed: 2, lines: [{ sign: "-", text: "old 1" }, { sign: "-", text: "old 2" }, { sign: "+", text: "new 1" }] });
  const multi = editPreview({ file_path: "b.ts", edits: [{ old_string: "x", new_string: "y" }, { old_string: "", new_string: "z\r\nw" }] });
  assert.deepEqual([multi.added, multi.removed], [3, 1]);
  const write = editPreview({ file_path: "c.md", content: "a\nb\nc\n" });
  assert.deepEqual([write.added, write.removed], [3, 0]);
  const long = editPreview({ file_path: "d.txt", content: Array.from({ length: 200 }, (_, i) => `line ${i}`).join("\n") });
  assert.equal(long.lines.length, 200);
  assert.equal(diffText(long).split("\n").length, 200);
  assert.equal(editPreview({ command: "npm test" }), null);
  assert.equal(editPreview({ file_path: "e.ts" }), null);
});

test("apply_patch text is read from any field Codex might put it in", async () => {
  const { editPreview } = await import("../../../src/desktop/ui/features/agent-status/approvals/editPreview.ts");
  const patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-old\n+new\n+more\n*** Add File: b.ts\n+fresh\n*** End Patch";
  const fromArray = editPreview({ command: ["apply_patch", patch] });
  assert.deepEqual(fromArray.files, ["src/a.ts", "b.ts"]);
  assert.deepEqual([fromArray.added, fromArray.removed], [3, 1]);
  assert.deepEqual(fromArray.lines[0], { sign: "@", text: "src/a.ts" });
  const single = editPreview({ input: "*** Begin Patch\n*** Update File: x.rs\n-a\n+b\n*** End Patch\n" });
  assert.deepEqual(single.lines, [{ sign: "-", text: "a" }, { sign: "+", text: "b" }]);
});

test("only a Claude Code ExitPlanMode permission request becomes a plan card", async () => {
  const { isPlanRequest, planFeedback, planText, PLAN_REJECTED_MESSAGE } = await import("../../../src/desktop/ui/features/agent-status/approvals/plan.ts");
  const base = { agent: "claudeCode", kind: "permission", toolName: "ExitPlanMode" };
  assert.equal(isPlanRequest(base), true);
  assert.equal(isPlanRequest({ ...base, agent: "codex" }), false);
  assert.equal(isPlanRequest({ ...base, kind: "question" }), false);
  assert.equal(isPlanRequest({ ...base, toolName: "Bash" }), false);
  assert.equal(isPlanRequest({ ...base, ask: { id: "a" } }), false);
  assert.equal(planText({ plan: "  # 计划\n1. 改岛\n" }), "# 计划\n1. 改岛");
  assert.equal(planText({}), "");
  assert.equal(planText(null), "");
  assert.equal(planFeedback("  先别动数据库 "), "先别动数据库");
  assert.equal(planFeedback("   "), PLAN_REJECTED_MESSAGE);
});

test("approval and question auto-expand policy gates expansion and prioritizes expandable requests while collapsed", async () => {
  const { pickActiveApprovalRequest, shouldAutoExpandRequest } = await import("../../../src/desktop/ui/features/agent-status/approvals/autoExpand.ts");
  const permission = { id: 1, kind: "permission" };
  const question = { id: 2, kind: "question" };

  assert.equal(shouldAutoExpandRequest(permission, { approval: true, question: false }), true);
  assert.equal(shouldAutoExpandRequest(question, { approval: true, question: false }), false);
  assert.equal(shouldAutoExpandRequest(permission, { approval: false, question: true }), false);
  assert.equal(shouldAutoExpandRequest(question, { approval: false, question: true }), true);
  assert.equal(shouldAutoExpandRequest(null, { approval: true, question: true }), false);

  assert.equal(pickActiveApprovalRequest([question, permission], { approval: true, question: false }, false), permission);
  assert.equal(pickActiveApprovalRequest([question, permission], { approval: true, question: false }, true), question);
  assert.equal(pickActiveApprovalRequest([question], { approval: true, question: false }, false), question);
  assert.equal(pickActiveApprovalRequest([], { approval: true, question: true }, false), null);
});
