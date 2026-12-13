import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { review } from "@fuyu/plugin-review";
import { ISSUE_CODES, check } from "../src/index.mjs";
import { copyFixture, editJson } from "./helpers.mjs";

test("plugin-cli check accepts valid fuyu.extensionPoints, fuyu.contributes and inject.required extensions", async () => {
  const dir = copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.engines.fuyu = ">=0.3.18-beta.1";
      pkg.fuyu.inject = { required: ["extensions"], optional: [] };
      pkg.fuyu.extensionPoints = {
        "someone.sinks/v1": {
          description: "Custom sinks",
          schema: { type: "object", required: ["id", "title"], properties: { id: { type: "string" }, title: { type: "string" } } },
        },
      };
      pkg.fuyu.contributes = {
        "someone.sinks/v1": [{ id: "self", title: "Self Sink" }],
        "translator.engines/v1": [{ id: "custom", label: "Custom" }],
      };
    });
  });
  const result = await check(dir);
  assert.deepEqual(result.errors.filter((issue) => issue.code !== "engines"), []);
  assert.equal(result.warnings.some((issue) => issue.code === "unknown"), false);
  const report = review({ newDir: dir });
  assert.deepEqual(report.summary.manifest.extensionPoints, ["someone.sinks/v1"]);
  assert.deepEqual(report.summary.manifest.contributes, ["someone.sinks/v1", "translator.engines/v1"]);
});

test("plugin-cli check rejects invalid extensionPoints scope and schema-mismatched self-contributes with documented codes", async () => {
  const dir = copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.engines.fuyu = ">=0.3.18-beta.1";
      pkg.fuyu.extensionPoints = {
        "other.sinks/v1": {},
        "someone.sinks/v1": {
          schema: { type: "object", required: ["title"], properties: { title: { type: "string", minLength: 2 } } },
        },
      };
      pkg.fuyu.contributes = {
        "someone.sinks/v1": [{ id: "broken", title: "" }],
      };
    });
  });
  const result = await check(dir);
  assert.equal(result.ok, false);
  const codes = new Set(result.errors.map((issue) => issue.code));
  assert.ok(codes.has("extension-point-scope"));
  assert.ok(codes.has("contributes-entry"));
  for (const issue of result.errors) {
    assert.ok(Object.hasOwn(ISSUE_CODES, issue.code), issue.code);
    assert.equal(issue.fix, ISSUE_CODES[issue.code]);
  }
});
