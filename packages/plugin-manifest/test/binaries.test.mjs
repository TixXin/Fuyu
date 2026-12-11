import assert from "node:assert/strict";
import { test } from "node:test";
import { archiveKind, binaryTarget, binaryUrl, manifestSchema, parseBinarySource, requirementsProblems, validateManifest } from "@fuyu/plugin-manifest";
import { withApp } from "./fixtures.mjs";

const HASH = "a".repeat(64);
const SOURCE = "https://github.com/someone/fuyu-weather/releases/download/bin-1.0.0/";
const issues = (result, key) => result[key].map((issue) => `${issue.path}:${issue.code}`);
const ffmpeg = (patch = {}) => ({
  source: SOURCE,
  license: "GPL-3.0-or-later",
  targets: {
    "win32-x64": { file: "ffmpeg-win32-x64.zip", sha256: HASH, path: "bin/ffmpeg.exe" },
    "darwin-arm64": { file: "ffmpeg-darwin-arm64", sha256: HASH },
  },
  ...patch,
});

test("a binary from the plugin's own release, pinned per target, passes", () => {
  const result = validateManifest(withApp((app) => {
    app.binaries = { ffmpeg: ffmpeg() };
    app.runtimes = { python: { version: ">=3.11", requirements: "python/requirements.txt" } };
  }));
  assert.deepEqual(issues(result, "errors"), []);
  assert.deepEqual(issues(result, "warnings"), []);
});

test("a binary from someone else's repository or not from a release is refused", () => {
  for (const source of [
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/",
    "https://example.com/ffmpeg/",
    "https://github.com/someone/fuyu-weather/releases/download/bin-1.0.0",
    "http://github.com/someone/fuyu-weather/releases/download/bin-1.0.0/",
  ]) {
    const result = validateManifest(withApp((app) => {
      app.binaries = { ffmpeg: ffmpeg({ source }) };
    }));
    assert.deepEqual(issues(result, "errors"), ["fuyu.binaries.ffmpeg.source:binary-source"], source);
  }
  const otherCase = validateManifest(withApp((app, pkg) => {
    pkg.repository = "https://github.com/SomeOne/Fuyu-Weather.git";
    app.binaries = { ffmpeg: ffmpeg() };
  }));
  assert.deepEqual(issues(otherCase, "errors"), []);
});

test("hashes, targets, names and archive paths are each checked", () => {
  const result = validateManifest(withApp((app) => {
    app.binaries = {
      python: ffmpeg(),
      Tool: ffmpeg(),
      ffmpeg: ffmpeg({
        targets: {
          "win32-ia32": { file: "a.exe", sha256: HASH },
          "linux-x64": { file: "ffmpeg.tar.gz", sha256: HASH.toUpperCase() },
          "darwin-x64": { file: "dir/ffmpeg", sha256: HASH, path: "ffmpeg" },
          "linux-arm64": { file: "ffmpeg.tgz", sha256: HASH, path: "../ffmpeg" },
        },
      }),
      empty: ffmpeg({ targets: {} }),
    };
  }));
  assert.deepEqual(issues(result, "errors").sort(), [
    "fuyu.binaries.Tool:binary-name",
    "fuyu.binaries.empty.targets:binary-target",
    "fuyu.binaries.ffmpeg.targets.darwin-x64.file:binary-path",
    "fuyu.binaries.ffmpeg.targets.darwin-x64.path:binary-path",
    "fuyu.binaries.ffmpeg.targets.linux-arm64.path:binary-path",
    "fuyu.binaries.ffmpeg.targets.linux-x64.path:binary-path",
    "fuyu.binaries.ffmpeg.targets.linux-x64.sha256:binary-sha256",
    "fuyu.binaries.ffmpeg.targets.win32-ia32:binary-target",
    "fuyu.binaries.python:binary-name",
  ]);
});

test("a listed platform with no target for a binary is a warning, not an error", () => {
  const result = validateManifest(withApp((app) => {
    app.platforms = ["windows", "macos", "linux"];
    app.binaries = { ffmpeg: ffmpeg() };
  }));
  assert.deepEqual(issues(result, "errors"), []);
  assert.deepEqual(issues(result, "warnings"), ["fuyu.binaries.ffmpeg.targets:binary-platform"]);
});

test("only Python 3 is a runtime, with a version Python understands", () => {
  const result = validateManifest(withApp((app) => {
    app.runtimes = { python: { version: "^3.11", requirements: "../req.txt" }, ruby: { version: "3.3" } };
  }));
  assert.deepEqual(issues(result, "errors").sort(), ["fuyu.runtimes.python.requirements:runtime-requirements", "fuyu.runtimes.python.version:runtime", "fuyu.runtimes.ruby:runtime"]);
  for (const version of [">=3.11", "==3.12", "~=3.12", "3.12", "3.12.4"]) {
    assert.deepEqual(issues(validateManifest(withApp((app) => { app.runtimes = { python: { version } }; })), "errors"), [], version);
  }
});

test("requirements must pin and hash every package from the index", () => {
  const good = `requests==2.32.3 \\\r\n    --hash=sha256:${HASH} \\\n    --hash=sha256:${"b".repeat(64)}\n    # via -r requirements.in\nidna==3.7 ; python_version >= "3.8" --hash=sha256:${HASH}\n`;
  assert.deepEqual(requirementsProblems(good), []);
  const bad = ["requests>=2", `numpy==2.0.0`, `git+https://github.com/x/y --hash=sha256:${HASH}`, "--index-url https://example.com/simple", `pkg @ https://example.com/pkg.whl --hash=sha256:${HASH}`].join("\n");
  assert.deepEqual(requirementsProblems(bad).map((problem) => problem.line), [1, 2, 3, 4, 5]);
});

test("targets, archives and download addresses are worked out the same way everywhere", () => {
  assert.equal(binaryTarget("win32", "x64"), "win32-x64");
  assert.equal(binaryTarget("darwin", "arm64"), "darwin-arm64");
  assert.equal(binaryTarget("freebsd", "x64"), null);
  assert.equal(archiveKind("a.ZIP"), "zip");
  assert.equal(archiveKind("a.tar.gz"), "tar.gz");
  assert.equal(archiveKind("a.tgz"), "tar.gz");
  assert.equal(archiveKind("a.tar.xz"), null);
  assert.deepEqual(parseBinarySource(SOURCE), { owner: "someone", repo: "fuyu-weather", tag: "bin-1.0.0" });
  assert.equal(parseBinarySource("https://github.com/someone/fuyu-weather/releases/download/../"), null);
  assert.equal(binaryUrl(ffmpeg(), "win32-x64"), `${SOURCE}ffmpeg-win32-x64.zip`);
  assert.equal(binaryUrl(ffmpeg(), "linux-x64"), null);
});

test("the editor schema knows binaries and runtimes", () => {
  const app = manifestSchema().properties.fuyu.properties;
  assert.ok(app.binaries.additionalProperties.properties.targets.propertyNames.enum.includes("darwin-arm64"));
  assert.ok(new RegExp(app.binaries.additionalProperties.properties.source.pattern).test(SOURCE));
  assert.ok(new RegExp(app.runtimes.properties.python.properties.version.pattern).test(">=3.11"));
});
