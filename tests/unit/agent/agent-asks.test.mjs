import assert from "node:assert/strict";
import test from "node:test";
import { askProvider, callerKey, isAllowedCaller, normalizeAsks, normalizeCallers, replyOf, withCaller, withoutCaller } from "../../../src/desktop/ui/features/agent-status/asks/askModel.ts";

const raw = (id, extra = {}) => ({ id, source: "mcp-codex", name: "Codex", cwd: "/w", title: `Q${id}`, body: null, options: [], allowText: false, askedAt: 1, expiresAt: 2, ...extra });

test("normalizeAsks keeps questions in the order they were asked and drops what the island cannot show", () => {
  const asks = normalizeAsks({
    asks: [raw(3), raw(1, { options: [{ id: "a", label: "A" }, { id: "", label: "x" }] }), { id: 2, source: "x" }, raw(-1), null],
  });
  assert.deepEqual(asks.map((ask) => ask.id), [1, 3]);
  assert.deepEqual(asks[0].options, [], "a single usable option falls back to yes / no instead of a one-button question");
  assert.deepEqual(normalizeAsks(null), []);
  assert.deepEqual(normalizeAsks({ asks: "x" }), []);
});

test("a caller is the MCP client together with its folder", () => {
  const callers = withCaller([], normalizeAsks({ asks: [raw(1)] })[0], 5);
  assert.equal(isAllowedCaller(callers, { source: "mcp-codex", cwd: "/w" }), true);
  assert.equal(isAllowedCaller(callers, { source: "mcp-codex", cwd: "/other" }), false, "allowing one project does not allow every project");
  assert.equal(isAllowedCaller(callers, { source: "mcp-cursor", cwd: "/w" }), false);
  assert.equal(withCaller(callers, normalizeAsks({ asks: [raw(2)] })[0], 9).length, 1, "allowing twice keeps one entry");
  assert.deepEqual(withoutCaller(callers, callerKey({ source: "mcp-codex", cwd: "/w" })), []);
  assert.deepEqual(normalizeCallers([{ source: "a", cwd: null }, { source: "a" }, { name: "no source" }, "x"]).map((caller) => caller.source), ["a"]);
});

test("the icon follows the MCP client name when it is a known agent", () => {
  assert.equal(askProvider("mcp-claude-code"), "claudeCode");
  assert.equal(askProvider("mcp-codex-mcp-client"), "codex");
  assert.equal(askProvider("mcp-cursor-vscode"), "cursor");
  assert.equal(askProvider("mcp-my-script"), null);
});

test("replyOf sends only what the user picked or wrote", () => {
  assert.deepEqual(replyOf({ option: "yes" }), { option: "yes", text: null });
  assert.deepEqual(replyOf({ text: "  later  " }), { option: null, text: "later" });
  assert.deepEqual(replyOf(undefined), { option: null, text: null });
});
