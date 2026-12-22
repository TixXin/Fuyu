import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import core from "../author-core.js";
import { OUTPUT, editorSchema, render } from "../scripts/gen-schema.mjs";

const { attachConfiguration, isPluginManifest, locatePath, parseCheckOutput, toProblems } = core;

const MANIFEST = `{
  "name": "@ann/probe",
  "description": "not the fuyu one",
  "fuyu": {
    "manifest": 1,
    "description": { "zh-CN": "探针" },
    "inject": {
      "required": ["clients", "timers"]
    }
  }
}
`;

test("the schema in the extension is the one plugin-manifest builds now", () => {
  assert.equal(readFileSync(OUTPUT, "utf8").replace(/\r\n/g, "\n"), render(), "run node packages/vscode-extension/scripts/gen-schema.mjs and commit the file");
});

test("the schema checks the fuyu section, and asks the rest of a plugin's fields only when there is one", () => {
  const schema = editorSchema();
  assert.deepEqual(Object.keys(schema.properties), ["fuyu"]);
  assert.deepEqual(schema.if, { required: ["fuyu"] });
  assert.ok(schema.then.required.includes("repository") && schema.then.required.includes("fuyu"));
  assert.equal(schema.then.properties.type.const, "module");
  assert.ok(schema.properties.fuyu.properties.categories.items.enum.length > 3);
});

test("only a package.json with a fuyu object is a plugin", () => {
  assert.equal(isPluginManifest(MANIFEST), true);
  assert.equal(isPluginManifest(`\uFEFF${MANIFEST}`), true, "a byte order mark");
  assert.equal(isPluginManifest('{ "name": "app", "fuyu": [] }'), false);
  assert.equal(isPluginManifest('{ "name": "app" }'), false);
  assert.equal(isPluginManifest("{ broken"), false);
});

test("a manifest path points at its own key, inside the fuyu section, not at a key of the same name elsewhere", () => {
  assert.deepEqual(locatePath(MANIFEST, "fuyu.description"), { line: 5, column: 4, length: 13 });
  assert.deepEqual(locatePath(MANIFEST, "fuyu.inject.required[1]"), { line: 7, column: 6, length: 10 });
  assert.deepEqual(locatePath(MANIFEST, "fuyu.nothing"), { line: 3, column: 2, length: 6 }, "an unknown key points at the deepest one found");
  assert.deepEqual(locatePath(MANIFEST, undefined), { line: 0, column: 0, length: 1 });
});

test("check --json becomes problems: manifest issues on package.json, source issues on their file and line", () => {
  const stdout = `kept agent rules\n${JSON.stringify({
    ok: false,
    errors: [{ path: "fuyu.description", code: "localized", message: "fuyu.description must map languages to text" }],
    warnings: [{ file: "src/island.tsx", line: 12, column: 5, code: "esbuild", message: "unused import" }],
  })}`;
  const result = parseCheckOutput(stdout);
  assert.equal(result.ok, false);
  assert.deepEqual(toProblems(result, MANIFEST), [
    { file: "package.json", line: 5, column: 4, length: 13, severity: "error", message: "fuyu.description: fuyu.description must map languages to text [localized]", code: "localized" },
    { file: "src/island.tsx", line: 11, column: 4, length: 1, severity: "warning", message: "unused import [esbuild]", code: "esbuild" },
  ]);
  assert.equal(parseCheckOutput("npm error could not determine executable to run"), null);
  assert.equal(parseCheckOutput('{ "ok": true }'), null);
});

test("the debug configuration attaches to the inspector fuyu-plugin dev --inspect opens", () => {
  assert.deepEqual(attachConfiguration(), {
    type: "node",
    request: "attach",
    name: "Fuyu: attach to the plugin host",
    address: "127.0.0.1",
    port: 9229,
    restart: true,
    sourceMaps: true,
    skipFiles: ["<node_internals>/**"],
  });
});
