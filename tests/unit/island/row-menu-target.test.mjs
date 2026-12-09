import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

function loadHelper(nodeGlobal) {
  const raw = readFileSync(path.join(ROOT, "src/components/list/isNodeTarget.ts"), "utf8");
  const code = ts.transpileModule(raw, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
  }).outputText;
  const exports = {};
  const module = { exports };
  const sandbox = { exports, module, console };
  if (nodeGlobal !== undefined) sandbox.Node = nodeGlobal;
  runInNewContext(code, sandbox);
  return module.exports.isNodeTarget;
}

test("isNodeTarget accepts only real Node instances", () => {
  class FakeNode {}
  const isNodeTarget = loadHelper(FakeNode);
  assert.equal(isNodeTarget(new FakeNode()), true);
  // A truthy non-Node target (for example `window`, which a window-level
  // listener receives as event.target) must not pass: passing it to
  // Node.contains is the TypeError reported in #1835.
  assert.equal(isNodeTarget({ contains: () => true }), false);
  assert.equal(isNodeTarget({}), false);
  assert.equal(isNodeTarget("div"), false);
  assert.equal(isNodeTarget(null), false);
  assert.equal(isNodeTarget(undefined), false);
});

test("isNodeTarget is safe when Node is undefined", () => {
  const isNodeTarget = loadHelper(undefined);
  assert.equal(isNodeTarget({}), false);
  assert.equal(isNodeTarget(null), false);
});
