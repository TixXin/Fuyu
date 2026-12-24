import assert from "node:assert/strict";
import test from "node:test";
import { parseToml } from "../../../scripts/check/toml.mjs";

test("the shapes our manifests use come out as data", () => {
  const parsed = parseToml([
    "[package]",
    'name = "github-issues" # the folder',
    "version.workspace = true",
    "",
    "[package.metadata.fuyu]",
    'title = { zh = "GitHub 问题", en = "GitHub Issues" }',
    "memory_mb = 64",
    "points = [",
    '  { kind = "island.page/v2", id = "issues" },',
    "]",
    "",
    "[target.'cfg(windows)'.dependencies]",
    'windows = { version = "0.62", features = [',
    '  "Win32_Foundation",',
    "] }",
    "",
    "[[package.metadata.list]]",
    "n = 1",
    "[[package.metadata.list]]",
    "n = 2",
  ].join("\r\n"));
  assert.equal(parsed.package.name, "github-issues");
  assert.deepEqual(parsed.package.version, { workspace: true });
  assert.equal(parsed.package.metadata.fuyu.title.zh, "GitHub 问题");
  assert.equal(parsed.package.metadata.fuyu.memory_mb, 64);
  assert.deepEqual(parsed.package.metadata.fuyu.points, [{ kind: "island.page/v2", id: "issues" }]);
  assert.deepEqual(parsed.target["cfg(windows)"].dependencies.windows.features, ["Win32_Foundation"]);
  assert.deepEqual(parsed.package.metadata.list, [{ n: 1 }, { n: 2 }]);
});

test("a manifest cargo would reject is not read as if it were fine", () => {
  assert.throws(() => parseToml('a = "open'), /第 1 行/);
  assert.throws(() => parseToml("[p]\na = 1\na = 2\n"), /写了两遍/);
  assert.throws(() => parseToml("a = 1 b = 2"), /第 1 行/);
});
