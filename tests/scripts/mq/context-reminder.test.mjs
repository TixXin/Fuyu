import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { contextReminder, lastContextTokens, readTail } from "../../../scripts/gate/contextReminder.mjs";

const turn = (tokens, extra = {}) => JSON.stringify({ type: "assistant", message: { usage: { input_tokens: 10, cache_read_input_tokens: tokens - 30, cache_creation_input_tokens: 20 } }, ...extra });

test("the context size comes from the newest main-conversation turn", () => {
  assert.equal(lastContextTokens([turn(100_000), turn(200_000), turn(900_000, { isSidechain: true }), '{"type":"user","text":"\\"usage\\""}', ""].join("\n")), 200_000);
  assert.equal(lastContextTokens(`{"broken": "usage"\n${turn(5000).slice(0, 40)}`), 0);
});

test("reading the end of a long transcript still finds the last turn", (t) => {
  const dir = mkdtempSync(path.join(tmpdir(), "context-tail-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, "long.jsonl");
  writeFileSync(file, `${turn(100_000)}\n${"占".repeat(20_000)}\n${turn(360_000)}\n`);
  assert.equal(lastContextTokens(readTail(file, 4096)), 360_000);
});

test("a session is reminded once at 350k, again 100k later, and afresh after it shrinks", (t) => {
  const stateDir = mkdtempSync(path.join(tmpdir(), "context-state-"));
  t.after(() => rmSync(stateDir, { recursive: true, force: true }));
  const at = (tokens, input = {}) => contextReminder({ hook_event_name: "PostToolUse", session_id: "s-1", transcript_path: "x", ...input }, { stateDir, read: () => turn(tokens) });
  assert.equal(at(349_000), null);
  assert.match(at(351_000), /35 万/);
  assert.equal(at(420_000), null);
  assert.match(at(451_000), /45 万/);
  assert.equal(at(60_000), null);
  assert.match(at(352_000), /35 万/);
  assert.equal(at(800_000, { agent_id: "a1" }), null);
  assert.equal(at(800_000, { session_id: "../x" }), null);
});

test("an unreadable transcript never disturbs the tool call", () => {
  assert.equal(contextReminder({ hook_event_name: "PostToolUse", session_id: "s-2", transcript_path: path.join(tmpdir(), "missing.jsonl") }), null);
});
