import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";
import { editDiff, runningToolVerb, toolLabel, toolVerbKey } from "../../../src/mobile/src/ui/session/toolLabel.ts";

const use = (callId, name = "Bash", input = '{"command":"ls"}') => ({ kind: "toolUse", callId, name, input });
const result = (callId, output = "ok", isError = false) => ({ kind: "toolResult", callId, output, isError, truncated: false });
const message = (id, role, blocks) => ({ id, seq: Number(id.replace(/\D/g, "")) || 0, role, blocks });
const cards = (messages) => pairTools(messages).flatMap((item) => item.blocks.filter((block) => block.kind === "tool"));

test("a call and its result in a later message become one card, and the result does not show again", () => {
  const out = pairTools([message("m1", "assistant", [{ kind: "text", text: "looking" }, use("c1")]), message("m2", "user", [result("c1", "a.txt")])]);
  assert.deepEqual(out[0].blocks, [{ kind: "text", text: "looking" }, { kind: "tool", name: "Bash", input: '{"command":"ls"}', result: result("c1", "a.txt") }]);
  assert.deepEqual(out[1].blocks, []);
});

test("a call whose result has not arrived yet stays as a card without a result", () => {
  assert.deepEqual(cards([message("m1", "assistant", [use("c1")])]), [{ kind: "tool", name: "Bash", input: '{"command":"ls"}', result: undefined }]);
});

test("a result that arrives before its call still pairs with it", () => {
  const out = cards([message("m1", "user", [result("c2", "done")]), message("m2", "assistant", [use("c2")])]);
  assert.equal(out.length, 1);
  assert.equal(out[0].result.output, "done");
});

test("two results for the same call give one card with the later result", () => {
  const out = cards([message("m1", "assistant", [use("c3")]), message("m2", "user", [result("c3", "first")]), message("m3", "user", [result("c3", "second", true)])]);
  assert.equal(out.length, 1);
  assert.equal(out[0].result.output, "second");
  assert.equal(out[0].result.isError, true);
});

test("results are matched by call id, not by position", () => {
  const out = cards([message("m1", "assistant", [use("a", "Read", '{"file_path":"/x/a.rs"}'), use("b", "Read", '{"file_path":"/x/b.rs"}')]), message("m2", "user", [result("b", "B"), result("a", "A")])]);
  assert.deepEqual(out.map((card) => [card.input, card.result.output]), [['{"file_path":"/x/a.rs"}', "A"], ['{"file_path":"/x/b.rs"}', "B"]]);
});

test("an orphan result is kept as its own card when it has something to show, and dropped when it is empty", () => {
  const out = cards([message("m1", "user", [result("lost", "boom", true), result("quiet", "   "), { kind: "toolResult", name: "Grep", output: "3 matches", isError: false, truncated: false }])]);
  assert.deepEqual(out.map((card) => [card.name, card.result.output]), [["", "boom"], ["Grep", "3 matches"]]);
});

test("pairing leaves the input messages untouched", () => {
  const input = [message("m1", "assistant", [use("c1")]), message("m2", "user", [result("c1")])];
  const before = JSON.stringify(input);
  pairTools(input);
  assert.equal(JSON.stringify(input), before);
});

test("common tool names from every agent read as a verb and a short target", () => {
  const cases = [
    ["Bash", '{"command":"pnpm test\\nmore"}', "toolRan", "pnpm test"],
    ["exec_command", '{"cmd":["git","status"]}', "toolRan", "git status"],
    ["Read", '{"file_path":"/Users/me/fuyu/src/resize.rs"}', "toolRead", "resize.rs"],
    ["read_file", '{"path":"C:\\\\repo\\\\main.rs"}', "toolRead", "main.rs"],
    ["Edit", '{"file_path":"src/a.ts","old_string":"x","new_string":"y"}', "toolEdited", "a.ts"],
    ["apply_patch", '{"path":"src/b.ts"}', "toolEdited", "b.ts"],
    ["Write", '{"file_path":"notes/c.md","content":"hi"}', "toolWrote", "c.md"],
    ["Grep", '{"pattern":"scale_factor"}', "toolSearched", "scale_factor"],
    ["WebFetch", '{"url":"https://example.com"}', "toolFetched", "https://example.com"],
    ["WebSearch", '{"query":"expo 58"}', "toolWebSearched", "expo 58"],
    ["Task", '{"description":"look around"}', "toolAgent", "look around"],
    ["TodoWrite", '{"todos":[]}', "toolTodos", null],
  ];
  for (const [name, input, verb, target] of cases) assert.deepEqual(toolLabel(name, input), { verb, name, target }, name);
});

test("an unknown tool shows its own name, with a target only when the input has a familiar field", () => {
  assert.deepEqual(toolLabel("mcp__github__create_issue", '{"title":"Crash on resize"}'), { verb: null, name: "mcp__github__create_issue", target: null });
  assert.deepEqual(toolLabel("deploy_site", '{"path":"dist/index.html"}'), { verb: null, name: "deploy_site", target: "dist/index.html" });
  assert.deepEqual(toolLabel("mystery", undefined), { verb: null, name: "mystery", target: null });
});

test("a cut-off input still yields the command so the card is not blank", () => {
  assert.equal(toolLabel("Bash", '{"command":"cargo test window::resize --manifest-path src/desk').target, "cargo test window::resize --manifest-path src/desk");
  assert.equal(toolLabel("Bash", "not json at all").target, null);
});

test("an edit counts removed and added lines, and a new file counts only additions", () => {
  assert.deepEqual(editDiff('{"old_string":"a\\nb","new_string":"c\\nd\\ne"}'), { removed: ["a", "b"], added: ["c", "d", "e"] });
  assert.deepEqual(editDiff('{"content":"one\\ntwo"}'), { removed: [], added: ["one", "two"] });
  assert.equal(editDiff('{"command":"ls"}'), null);
  assert.equal(editDiff('{"old_string":"a","new_str'), null);
});

test("L-44: in-flight tool calls use progressive verbs and completed tool calls use past-tense verbs", () => {
  const bash = toolLabel("Bash", '{"command":"pnpm test:changed"}');
  const runningKey = toolVerbKey(bash.verb, true);
  const doneKey = toolVerbKey(bash.verb, false);
  assert.equal(runningKey, "workingToolRun");
  assert.equal(doneKey, "toolRan");
  assert.equal(zh[runningKey], "正在运行");
  assert.equal(zh[doneKey], "运行了");
  assert.equal(en[runningKey], "Running");
  assert.equal(en[doneKey], "Ran");

  const verbs = ["toolRan", "toolRead", "toolEdited", "toolWrote", "toolSearched", "toolFetched", "toolWebSearched", "toolAgent", "toolTodos", "toolListed"];
  for (const verb of verbs) {
    const active = runningToolVerb(verb);
    assert.ok(active, verb);
    assert.equal(toolVerbKey(verb, true), active);
    assert.equal(toolVerbKey(verb, false), verb);
    assert.ok(zh[active], active);
    assert.ok(en[active], active);
    assert.notEqual(zh[active], zh[verb], verb);
  }
  assert.equal(toolVerbKey(null, true), null);
  assert.equal(toolVerbKey(null, false), null);
});
