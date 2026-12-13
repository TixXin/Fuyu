import assert from "node:assert/strict";
import { test } from "node:test";
import {
  MAX_COMMAND_PAYLOAD_TYPES,
  SEMANTIC_PAYLOAD_TYPES,
  isSemanticPayloadType,
  payloadBaseType,
  semanticPayloadCompatible,
  semanticPayloadMatches,
  validateManifest,
} from "../src/index.mjs";
import { withApp } from "./fixtures.mjs";

test("semantic payload helpers recognize base types, json subtypes and compatibility rules", () => {
  assert.deepEqual(SEMANTIC_PAYLOAD_TYPES, ["text/plain", "text/markdown", "url", "file", "files", "image", "json"]);
  assert.equal(MAX_COMMAND_PAYLOAD_TYPES, 8);
  for (const type of SEMANTIC_PAYLOAD_TYPES) {
    assert.equal(isSemanticPayloadType(type), true, type);
    assert.equal(payloadBaseType(type), type);
  }
  assert.equal(isSemanticPayloadType("json/invoice-v1"), true);
  assert.equal(payloadBaseType("json/invoice-v1"), "json");
  assert.equal(isSemanticPayloadType("json/Bad_Upper"), false);
  assert.equal(isSemanticPayloadType("audio/mp3"), false);
  assert.equal(isSemanticPayloadType(""), false);

  assert.equal(semanticPayloadMatches("image", "image"), true);
  assert.equal(semanticPayloadMatches("json/invoice-v1", "json"), true);
  assert.equal(semanticPayloadMatches("json", "json/invoice-v1"), false);
  assert.equal(semanticPayloadMatches("text/markdown", "text/plain"), true);
  assert.equal(semanticPayloadMatches("url", "text/plain"), true);
  assert.equal(semanticPayloadMatches("text/plain", "text/markdown"), false);
  assert.equal(semanticPayloadMatches("file", "files"), true);
  assert.equal(semanticPayloadMatches("files", "file"), false);
  assert.equal(semanticPayloadCompatible("text/markdown", ["image", "text/plain"]), true);
  assert.equal(semanticPayloadCompatible("image", ["text/plain"]), false);
});

test("fuyu.commands[].accepts and produces accept valid payload types on both run and view commands", () => {
  const pkg = withApp((app) => {
    app.commands = [
      {
        id: "ocr",
        title: { "zh-CN": "识别图片", en: "OCR Image" },
        mode: "run",
        accepts: ["image", "file"],
        produces: ["text/markdown", "json/ocr-blocks"],
      },
      {
        id: "preview",
        title: { "zh-CN": "预览笔记", en: "Preview Note" },
        mode: "view",
        accepts: ["text/markdown", "text/plain", "url"],
        produces: ["json"],
      },
    ];
  });
  const result = validateManifest(pkg);
  assert.equal(result.ok, true, JSON.stringify(result.errors));
  assert.deepEqual(result.warnings, []);
});

test("fuyu.commands[].accepts and produces reject invalid types, non-arrays, and lists over 8 items", () => {
  const invalidType = withApp((app) => {
    app.commands = [
      {
        id: "bad",
        title: { "zh-CN": "坏", en: "Bad" },
        accepts: ["image", "video/mp4"],
        produces: ["json/UPPER"],
      },
    ];
  });
  const res1 = validateManifest(invalidType);
  assert.equal(res1.ok, false);
  assert.deepEqual(
    res1.errors.map((issue) => [issue.path, issue.code]),
    [
      ["fuyu.commands[0].accepts[1]", "command-payload-type"],
      ["fuyu.commands[0].produces[0]", "command-payload-type"],
    ],
  );

  const tooMany = withApp((app) => {
    app.commands = [
      {
        id: "many",
        title: { "zh-CN": "多", en: "Many" },
        accepts: ["text/plain", "text/markdown", "url", "file", "files", "image", "json", "json/a", "json/b"],
        produces: "text/plain",
      },
    ];
  });
  const res2 = validateManifest(tooMany);
  assert.equal(res2.ok, false);
  assert.deepEqual(
    res2.errors.map((issue) => [issue.path, issue.code]),
    [
      ["fuyu.commands[0].accepts", "too-many"],
      ["fuyu.commands[0].produces", "type"],
    ],
  );

  const dup = withApp((app) => {
    app.commands = [
      {
        id: "dup",
        title: { "zh-CN": "重复", en: "Dup" },
        accepts: ["image", "image"],
      },
    ];
  });
  const res3 = validateManifest(dup);
  assert.equal(res3.ok, true);
  assert.deepEqual(
    res3.warnings.map((issue) => [issue.path, issue.code]),
    [["fuyu.commands[0].accepts", "duplicate"]],
  );
});
