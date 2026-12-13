import assert from "node:assert/strict";
import { test } from "node:test";
import { MAX_CONTRIBUTIONS_PER_POINT, MAX_EXTENSION_POINTS, contributesOf, extensionPointsOf, validateExtensionValue, validateManifest } from "../src/index.mjs";
import { withApp } from "./fixtures.mjs";

function codes(result) {
  return result.errors.map((issue) => issue.code);
}

test("fuyu.extensionPoints accepts valid scoped definitions with schema and multiple", () => {
  const pkg = withApp((app, root) => {
    root.name = "@alice/notes";
    root.repository = "github:alice/notes";
    app.provides = [];
    app.extensionPoints = {
      "alice.sinks/v1": {
        description: { "zh-CN": "笔记保存目标", en: "Note save sinks" },
        multiple: true,
        schema: {
          type: "object",
          required: ["id", "title"],
          properties: {
            id: { type: "string", minLength: 1, maxLength: 64 },
            title: { type: "string", minLength: 1 },
            format: { type: "string", enum: ["markdown", "html"] },
          },
          additionalProperties: true,
        },
      },
    };
  });
  const result = validateManifest(pkg);
  assert.equal(result.ok, true, JSON.stringify(result.errors));
  const points = extensionPointsOf(result.app);
  assert.equal(points["alice.sinks/v1"].multiple, true);
  assert.equal(points["alice.sinks/v1"].schema.type, "object");
});

test("fuyu.extensionPoints blocks third-party unscoped or cross-scope names, but allows builtin unscoped names", () => {
  const unscoped = withApp((app, root) => {
    root.name = "@alice/notes";
    root.repository = "github:alice/notes";
    app.provides = [];
    app.extensionPoints = { "translator.engines/v1": { description: "Engines" } };
  });
  assert.ok(codes(validateManifest(unscoped)).includes("extension-point-scope"));
  assert.equal(validateManifest(unscoped, { builtin: true }).ok, true);

  const crossScope = withApp((app, root) => {
    root.name = "@alice/notes";
    root.repository = "github:alice/notes";
    app.provides = [];
    app.extensionPoints = { "bob.sinks/v1": {} };
  });
  assert.ok(codes(validateManifest(crossScope)).includes("extension-point-scope"));

  const badName = withApp((app, root) => {
    root.name = "@alice/notes";
    root.repository = "github:alice/notes";
    app.provides = [];
    app.extensionPoints = { "NotValid": {} };
  });
  assert.ok(codes(validateManifest(badName)).includes("extension-point-name"));
});

test("fuyu.extensionPoints enforces max count and schema subset depth/keyword limits", () => {
  const tooMany = withApp((app, root) => {
    root.name = "@alice/notes";
    root.repository = "github:alice/notes";
    app.provides = [];
    app.extensionPoints = Object.fromEntries(Array.from({ length: MAX_EXTENSION_POINTS + 1 }, (_, idx) => [`alice.p${idx}/v1`, {}]));
  });
  assert.ok(codes(validateManifest(tooMany)).includes("extension-point-limit"));

  const badKeyword = withApp((app, root) => {
    root.name = "@alice/notes";
    root.repository = "github:alice/notes";
    app.provides = [];
    app.extensionPoints = { "alice.sinks/v1": { schema: { type: "object", patternProperties: { "^x": { type: "string" } } } } };
  });
  assert.ok(codes(validateManifest(badKeyword)).includes("extension-point-schema"));

  let deep = { type: "string" };
  for (let i = 0; i < 8; i += 1) deep = { type: "object", properties: { next: deep } };
  const tooDeep = withApp((app, root) => {
    root.name = "@alice/notes";
    root.repository = "github:alice/notes";
    app.provides = [];
    app.extensionPoints = { "alice.sinks/v1": { schema: deep } };
  });
  assert.ok(codes(validateManifest(tooDeep)).includes("extension-point-schema"));
});

test("fuyu.contributes validates point names, array bounds, JSON values, size limits, and works with extends activation", () => {
  const valid = withApp((app, root) => {
    root.name = "@bob/obsidian";
    root.repository = "github:bob/obsidian";
    app.provides = [];
    app.activation = ["extends:alice.sinks/v1"];
    app.contributes = {
      "alice.sinks/v1": [{ id: "obsidian", title: "Obsidian", command: "weather.refresh", format: "markdown" }],
      "translator.engines/v1": [{ id: "local", label: "Local" }],
    };
  });
  const res = validateManifest(valid);
  assert.equal(res.ok, true, JSON.stringify(res.errors));
  const contrib = contributesOf(res.app);
  assert.equal(contrib["alice.sinks/v1"].length, 1);

  const badPoint = withApp((app) => {
    app.provides = [];
    app.contributes = { "bad name": [{ id: "a" }] };
  });
  assert.ok(codes(validateManifest(badPoint)).includes("contributes-point"));

  const emptyList = withApp((app) => {
    app.provides = [];
    app.contributes = { "alice.sinks/v1": [] };
  });
  assert.ok(codes(validateManifest(emptyList)).includes("contributes-entry"));

  const tooManyItems = withApp((app) => {
    app.provides = [];
    app.contributes = { "alice.sinks/v1": Array.from({ length: MAX_CONTRIBUTIONS_PER_POINT + 1 }, (_, i) => ({ id: `i${i}` })) };
  });
  assert.ok(codes(validateManifest(tooManyItems)).includes("contributes-entry"));

  const huge = withApp((app) => {
    app.provides = [];
    app.contributes = { "alice.sinks/v1": [{ id: "big", blob: "x".repeat(70 * 1024) }] };
  });
  assert.ok(codes(validateManifest(huge)).includes("contributes-entry"));
});

test("validateExtensionValue checks types, required fields, enums, lengths, numbers, arrays and additionalProperties", () => {
  const schema = {
    type: "object",
    required: ["title", "format"],
    properties: {
      title: { type: "string", minLength: 2, maxLength: 10 },
      format: { type: "string", enum: ["md", "txt"] },
      priority: { type: "integer", minimum: 1, maximum: 5 },
      tags: { type: "array", maxItems: 2, items: { type: "string" } },
    },
    additionalProperties: false,
  };
  assert.equal(validateExtensionValue(schema, { title: "Vault", format: "md", priority: 2, tags: ["a"] }).ok, true);
  assert.equal(validateExtensionValue(schema, { title: "V", format: "html", priority: 1.5, tags: ["a", "b", "c"], extra: 1 }).ok, false);
});
