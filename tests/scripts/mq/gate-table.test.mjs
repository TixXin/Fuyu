import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";
import { touches } from "../../../scripts/gate/gate.mjs";
import { RULES } from "../../../scripts/gate/rules.mjs";

const ROOT = resolve("/", "repo");
const rule = (id) => RULES.find((entry) => entry.id === id);
const shell = (command) => ({ tool_name: "Bash", tool_input: { command } });

test("docs/architecture/workflow/gate.md lists every row of the table and nothing else", () => {
  const doc = readFileSync(new URL("../../../docs/architecture/workflow/gate.md", import.meta.url), "utf8");
  const listed = doc.split(/\r?\n/).map((line) => line.match(/^\| `([\w-]+)` \|/)?.[1]).filter(Boolean);
  assert.deepEqual(listed.sort(), RULES.map((entry) => entry.id).sort());
});

test("pushing needs the lander's skill; looking at what is pending does not", () => {
  assert.ok(touches(rule("fuyu-land"), shell("pnpm mq:land --yes --unverified --upto abc123"), ROOT));
  assert.ok(touches(rule("fuyu-land"), shell("pnpm mq:verify abc123 --only regression"), ROOT));
  assert.equal(touches(rule("fuyu-land"), shell("pnpm mq:pending"), ROOT), null);
  assert.equal(touches(rule("fuyu-land"), shell("pnpm mq:bring --dry-run"), ROOT), null);
});
