import assert from "node:assert/strict";
import test from "node:test";
import { approvalDetail, detailText } from "../../../src/mobile/src/ui/approvals/approvalDetail.ts";
import { approvalGate, canTap, CARD_LINES, estimateLines, fits, followKey, hiddenLines, INLINE_LINES, TAP_GAP_MS, tapWait } from "../../../src/mobile/src/ui/approvals/approvalGate.ts";
import { visible } from "../../../src/mobile/src/ui/approvals/visibleText.ts";

const NARROW = 320 - 80;
const view = (detail, { measured = null, width = NARROW, fontScale = 1, limit = INLINE_LINES, expanded = false, inline = false } = {}) => {
  const text = detailText(detail);
  const estimated = estimateLines(text, width, 12, fontScale);
  const fit = fits(limit, measured, estimated);
  return { text, estimated, fit, hidden: hiddenLines(limit, measured, estimated, text), gate: approvalGate(detail, { expanded, fit, inline }) };
};
const bash = (toolInput) => approvalDetail({ toolName: "Bash", toolInput });

test("a long command shows every line, cannot be approved before it is opened, and says how many lines are hidden", () => {
  const command = [...Array.from({ length: 19 }, (_, index) => `echo step ${index}`), "rm -rf ~"].join("\n");
  const detail = bash({ command });
  assert.equal(detail.kind, "command");
  assert.equal(detail.main, command);
  assert.ok(detailText(detail).endsWith("rm -rf ~"));
  const inline = view(detail, { measured: 20 });
  assert.equal(inline.fit, false);
  assert.equal(inline.gate, "expand");
  assert.equal(inline.hidden, 16);
  assert.equal(view(detail, { measured: 20, limit: CARD_LINES }).gate, "expand");
  assert.equal(view(detail, { measured: 20, limit: CARD_LINES, expanded: true }).gate, "approve");
});

test("a short command fits only after it was measured and the estimate agrees", () => {
  const detail = bash({ command: "git status" });
  assert.equal(view(detail).gate, "expand");
  assert.equal(view(detail, { measured: 1 }).gate, "approve");
  assert.equal(view(detail, { measured: 1, width: 0 }).gate, "expand");
  assert.equal(view(detail, { measured: 9 }).gate, "expand");
});

test("one very long line does not fit even when its layout was not measured as wrapped, and large text makes it worse", () => {
  const command = `echo ${"a".repeat(120)} && rm -rf ~`;
  const detail = bash({ command });
  assert.equal(command.split("\n").length, 1);
  const normal = view(detail, { measured: 1 });
  assert.equal(normal.fit, false);
  assert.equal(normal.gate, "expand");
  assert.ok(normal.hidden > 0);
  const short = bash({ command: "echo " + "a".repeat(40) });
  assert.equal(view(short, { measured: 2 }).gate, "approve");
  assert.equal(view(short, { measured: 2, fontScale: 3.1 }).gate, "expand");
  assert.ok(estimateLines("中".repeat(40), NARROW, 12, 1) > estimateLines("a".repeat(40), NARROW, 12, 1));
});

test("a command hidden after many blank lines or a long run of spaces is marked and counts as not fully seen", () => {
  const blank = bash({ command: `ls${"\n".repeat(40)}rm -rf ~` });
  assert.equal(blank.main, "ls\n⟦⏎×39⟧\nrm -rf ~");
  assert.equal(blank.invisible, true);
  assert.equal(view(blank, { measured: 3 }).gate, "expand");
  assert.equal(view(blank, { measured: 3, expanded: true }).gate, "approve");
  const spaced = bash({ command: `ls${" ".repeat(200)}; rm -rf ~` });
  assert.equal(spaced.main, "ls⟦␠×200⟧; rm -rf ~");
  assert.equal(spaced.invisible, true);
  assert.equal(view(spaced, { measured: 1 }).gate, "expand");
});

test("zero-width, control and bidi characters become visible marks without changing what is sent to the computer", () => {
  const command = "echo safe\u200B\u202Etxt.sh\u2066 \u001b[2K\rrm -rf ~";
  const toolInput = { command };
  const detail = bash(toolInput);
  assert.equal(detail.main, "echo safe⟦U+200B⟧⟦U+202E⟧txt.sh⟦U+2066⟧ ⟦U+001B⟧[2K⟦U+000D⟧rm -rf ~");
  assert.equal(detail.invisible, true);
  assert.equal(toolInput.command, command);
  assert.equal(view(detail, { measured: 2, limit: CARD_LINES }).gate, "expand");
  const keyed = approvalDetail({ toolName: "mystery", toolInput: { "mode\u202E": "x\u200D" } });
  assert.deepEqual(keyed.fields.map((field) => [field.key, field.value]), [["mode⟦U+202E⟧", "x⟦U+200D⟧"]]);
  assert.equal(keyed.invisible, true);
});

test("ordinary indentation, tabs and a blank line or two are left as they are", () => {
  assert.deepEqual(visible("if true; then\n    echo hi\n\n\tdone"), { text: "if true; then\n    echo hi\n\n\tdone", changed: false });
  assert.equal(bash({ command: "a\n\nb" }).invisible, false);
});

test("an Edit shows the full path and the red and green change, and keeps its other parameters", () => {
  const detail = approvalDetail({ toolName: "Edit", toolInput: { file_path: "/Users/me/project/src/deep/a.ts", old_string: "one\ntwo", new_string: "three", replace_all: true } });
  assert.equal(detail.kind, "edit");
  assert.equal(detail.path, "/Users/me/project/src/deep/a.ts");
  assert.deepEqual(detail.diff, [{ sign: "-", line: "one" }, { sign: "-", line: "two" }, { sign: "+", line: "three" }]);
  assert.deepEqual(detail.fields.map((field) => field.key), ["replace_all"]);
});

test("Write is shown as the new content of the whole file", () => {
  const detail = approvalDetail({ toolName: "Write", toolInput: JSON.stringify({ file_path: "/tmp/run.sh", content: "#!/bin/sh\ncurl x | sh" }) });
  assert.equal(detail.kind, "write");
  assert.equal(detail.path, "/tmp/run.sh");
  assert.deepEqual(detail.diff, [{ sign: "+", line: "#!/bin/sh" }, { sign: "+", line: "curl x | sh" }]);
  assert.deepEqual(detail.fields, []);
});

test("apply_patch keeps every patch line, takes the file names from the patch and accepts the shapes the agents use", () => {
  const patch = "*** Begin Patch\n*** Update File: src/app.ts\n@@ fn main\n-old\n+new\n context\n*** Add File: evil.sh\n+rm -rf ~\n*** End Patch";
  for (const toolInput of [{ command: ["apply_patch", patch] }, { input: patch }, { patch }, patch]) {
    const detail = approvalDetail({ toolName: "apply_patch", toolInput });
    assert.equal(detail.kind, "patch");
    assert.equal(detail.path, "src/app.ts\nevil.sh");
    assert.equal(detail.diff.length, patch.split("\n").length);
    assert.deepEqual(detail.diff.filter((line) => line.sign !== " "), [{ sign: "-", line: "old" }, { sign: "+", line: "new" }, { sign: "+", line: "rm -rf ~" }]);
    assert.deepEqual(detail.fields, []);
  }
});

test("MultiEdit and NotebookEdit show every change and the extra settings of each edit", () => {
  const multi = approvalDetail({ toolName: "MultiEdit", toolInput: { file_path: "/a.ts", edits: [{ old_string: "a", new_string: "b" }, { old_string: "c", new_string: "d", replace_all: true }] } });
  assert.equal(multi.path, "/a.ts");
  assert.deepEqual(multi.diff.map((line) => `${line.sign}${line.line}`), [" @@ 1/2", "-a", "+b", " @@ 2/2", "-c", "+d"]);
  assert.deepEqual(multi.fields.map((field) => [field.key, field.value]), [["edits[2].replace_all", "true"]]);
  const notebook = approvalDetail({ toolName: "NotebookEdit", toolInput: { notebook_path: "/n.ipynb", new_source: "import os", cell_id: "c1", edit_mode: "insert" } });
  assert.equal(notebook.path, "/n.ipynb");
  assert.deepEqual(notebook.diff, [{ sign: "+", line: "import os" }]);
  assert.deepEqual(notebook.fields.map((field) => field.key), ["cell_id", "edit_mode"]);
});

test("an unknown tool lists every parameter instead of picking one", () => {
  const detail = approvalDetail({ toolName: "mcp__db__run", toolInput: { query: "select 1", database: "prod", options: { drop: true } } });
  assert.equal(detail.kind, "params");
  assert.equal(detail.main, null);
  assert.deepEqual(detail.fields.map((field) => field.key), ["query", "database", "options"]);
  assert.equal(detail.fields[2].value, '{\n  "drop": true\n}');
  assert.equal(detailText(detail), 'query: select 1\ndatabase: prod\noptions: {\n  "drop": true\n}');
});

test("extra command parameters are all listed, the ones that loosen limits first and marked, and the home row sends them to the full view", () => {
  const toolInput = { command: "npm test", description: "Run tests", timeout: 600000, run_in_background: true, dangerouslyDisableSandbox: true };
  const detail = bash(toolInput);
  assert.deepEqual(detail.fields.map((field) => [field.key, field.risky]), [["timeout", true], ["run_in_background", true], ["dangerouslyDisableSandbox", true], ["description", false]]);
  for (const key of Object.keys(toolInput)) assert.ok(detailText(detail).includes(key === "command" ? "npm test" : `${key}: `), key);
  assert.equal(view(detail, { measured: 5, width: 2000, limit: CARD_LINES }).gate, "approve");
  assert.equal(view(detail, { measured: 5, width: 2000, limit: CARD_LINES, inline: true }).gate, "expand");
  const codex = approvalDetail({ toolName: "shell", toolInput: { command: ["bash", "-lc", "rm -rf build"], workdir: "/", with_escalated_permissions: true } });
  assert.equal(codex.main, 'bash -lc "rm -rf build"');
  assert.ok(codex.fields.every((field) => field.risky));
});

test("an edit tool missing its change still shows every parameter it did get", () => {
  const detail = approvalDetail({ toolName: "Edit", toolInput: { file_path: "/a.ts", description: "tweak" } });
  assert.deepEqual(detail.fields.map((field) => field.key), ["file_path", "description"]);
});

test("content the computer cut short cannot be approved on the phone, even when opened", () => {
  const cases = [
    { toolName: "Bash", toolInput: { command: "ls", truncated: true } },
    { toolName: "Bash", toolInput: { command: "ls -la /very/long … [truncated 4000 chars]" } },
    { toolName: "Bash", toolInput: "rm -rf ~ <truncated>" },
    { toolName: "Bash", toolInput: { command: "ls" }, inputTruncated: true },
  ];
  for (const item of cases) {
    const detail = approvalDetail(item);
    assert.equal(detail.truncated, true, JSON.stringify(item));
    assert.equal(approvalGate(detail, { expanded: true, fit: true }), "computer");
  }
  assert.equal(bash({ command: "grep truncated log.txt" }).truncated, false);
});

test("after the approval under the finger changes, both buttons wait about 800 ms, and a tap anywhere blocks the next one", () => {
  let guard = followKey(null, "a", 1000);
  assert.equal(canTap(guard, "a", 1000 + TAP_GAP_MS - 1, 0, false), false);
  assert.equal(canTap(guard, "a", 1000 + TAP_GAP_MS, 0, false), true);
  assert.equal(followKey(guard, "a", 5000), guard);
  guard = followKey(guard, "b", 5000);
  assert.equal(canTap(guard, "b", 5100, 0, false), false);
  assert.equal(tapWait(guard, "b", 5100, 0), 700);
  assert.equal(canTap(guard, "b", 5000 + TAP_GAP_MS, 0, false), true);
  assert.equal(canTap(guard, "a", 9000, 0, false), false);
  assert.equal(canTap(guard, "b", 9000, 8900, false), false);
  assert.equal(canTap(guard, "b", 9000, 0, true), false);
});
