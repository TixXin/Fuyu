import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { inspectMobileDeps, mobileDepsHash, mobileDepsStampPath, mobileExpoTsconfigPath, needsMobileInstall, writeMobileDepsStamp } from "../../../scripts/regression/mobile-deps.mjs";

function makeMobileRoot(files) {
  const root = mkdtempSync(path.join(tmpdir(), "fuyu-mobile-deps-"));
  for (const [rel, content] of Object.entries(files)) {
    const full = path.join(root, rel);
    mkdirSync(path.dirname(full), { recursive: true });
    writeFileSync(full, content, "utf8");
  }
  return root;
}

test("mobileDepsHash normalizes line endings and changes when lockfile, package.json, or workspace changes", () => {
  assert.equal(mobileDepsHash({}), null);
  const lf = mobileDepsHash({ lockfile: "lockfileVersion: '9.0'\nimporters:\n  .:\n", packageJson: '{"dependencies":{"expo":"1"}}\n', workspace: "packages:\n  - .\n" });
  const crlf = mobileDepsHash({ lockfile: "lockfileVersion: '9.0'\r\nimporters:\r\n  .:\r\n", packageJson: '{"dependencies":{"expo":"1"}}\r\n', workspace: "packages:\r\n  - .\r\n" });
  assert.equal(lf, crlf);
  assert.match(lf, /^[0-9a-f]{64}$/);
  assert.notEqual(lf, mobileDepsHash({ lockfile: "lockfileVersion: '9.0'\nimporters:\n  .:\n    expo-camera: 1\n", packageJson: '{"dependencies":{"expo":"1"}}\n', workspace: "packages:\n  - .\n" }));
  assert.notEqual(lf, mobileDepsHash({ lockfile: "lockfileVersion: '9.0'\nimporters:\n  .:\n", packageJson: '{"dependencies":{"expo":"2"}}\n', workspace: "packages:\n  - .\n" }));
  assert.notEqual(lf, mobileDepsHash({ lockfile: "lockfileVersion: '9.0'\nimporters:\n  .:\n", packageJson: '{"dependencies":{"expo":"1"}}\n', workspace: "packages:\n  - .\noverrides:\n  a: 1\n" }));
});

test("needsMobileInstall covers missing expo, missing or stale stamp, matching stamp, and lockfile-less fallback", () => {
  assert.equal(needsMobileInstall({ hasExpoTsconfig: false, expectedHash: "abc", installedHash: "abc" }), true);
  assert.equal(needsMobileInstall({ hasExpoTsconfig: false, expectedHash: null, installedHash: null }), true);
  assert.equal(needsMobileInstall({ hasExpoTsconfig: true, expectedHash: "abc", installedHash: null }), true);
  assert.equal(needsMobileInstall({ hasExpoTsconfig: true, expectedHash: "abc", installedHash: "def" }), true);
  assert.equal(needsMobileInstall({ hasExpoTsconfig: true, expectedHash: "abc", installedHash: "abc\n" }), false);
  assert.equal(needsMobileInstall({ hasExpoTsconfig: true, expectedHash: null, installedHash: null }), false);
});

test("inspectMobileDeps and writeMobileDepsStamp detect new dependencies even when expo is already installed", (t) => {
  const root = makeMobileRoot({
    "src/mobile/pnpm-lock.yaml": "lockfileVersion: '9.0'\nimporters:\n  .:\n    expo: 1\n",
    "src/mobile/package.json": '{"dependencies":{"expo":"1"}}\n',
    "src/mobile/node_modules/expo/tsconfig.base.json": "{}\n",
  });
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const first = inspectMobileDeps(root);
  assert.equal(first.hasExpoTsconfig, true);
  assert.equal(first.installedHash, null);
  assert.equal(first.needed, true);

  assert.equal(writeMobileDepsStamp(root, first.expectedHash), true);
  assert.equal(readFileSync(mobileDepsStampPath(root), "utf8").trim(), first.expectedHash);
  assert.equal(inspectMobileDeps(root).needed, false);

  writeFileSync(path.join(root, "src", "mobile", "pnpm-lock.yaml"), "lockfileVersion: '9.0'\nimporters:\n  .:\n    expo: 1\n    expo-camera: 1\n");
  const updated = inspectMobileDeps(root);
  assert.notEqual(updated.expectedHash, first.expectedHash);
  assert.equal(updated.needed, true);

  writeMobileDepsStamp(root, updated.expectedHash);
  assert.equal(inspectMobileDeps(root).needed, false);

  unlinkSync(mobileExpoTsconfigPath(root));
  assert.equal(inspectMobileDeps(root).needed, true);
  assert.equal(existsSync(mobileDepsStampPath(root)), true);
});
