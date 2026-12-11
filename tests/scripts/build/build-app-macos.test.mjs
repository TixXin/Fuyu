import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { APP_NAME, checkBuiltApp, installApp, signingEnv } from "../../../scripts/build/build-app-macos.mjs";
import { SHIPPED_FILES } from "../../../scripts/plugins-v3/release-resources.mjs";

function bundle(dir, text) {
  const binary = path.join(dir, APP_NAME, "Contents", "MacOS");
  mkdirSync(binary, { recursive: true });
  writeFileSync(path.join(binary, "fuyu"), text);
  return path.join(dir, APP_NAME);
}

test("the built app replaces the one in Applications and leaves nothing beside it", () => {
  const root = mkdtempSync(path.join(tmpdir(), "build-app-"));
  try {
    const applications = path.join(root, "Applications");
    const first = installApp(bundle(path.join(root, "one"), "1"), applications);
    assert.equal(readFileSync(path.join(first, "Contents", "MacOS", "fuyu"), "utf8"), "1");
    const second = installApp(bundle(path.join(root, "two"), "2"), applications);
    assert.equal(second, first);
    assert.equal(readFileSync(path.join(second, "Contents", "MacOS", "fuyu"), "utf8"), "2");
    assert.deepEqual(readdirSync(applications), [APP_NAME]);
    assert.ok(existsSync(path.join(root, "two", APP_NAME)), "the build output stays where it was");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a built app without the plugin host or a valid signature is refused before it reaches Applications", () => {
  const root = mkdtempSync(path.join(tmpdir(), "build-app-check-"));
  try {
    const app = bundle(root, "1");
    const calls = [];
    const codesign = (status) => (command, args) => {
      calls.push([command, ...args]);
      return { status, stderr: status === 0 ? "" : "code has no resources but signature indicates they must be present" };
    };
    assert.match(checkBuiltApp(app, codesign(0)), /plugins-v3[/\\]host[/\\]main\.mjs/);
    assert.deepEqual(calls, [], "codesign is not asked about an app that lacks its resources");
    for (const file of SHIPPED_FILES) {
      const full = path.join(app, "Contents", "Resources", file);
      mkdirSync(path.dirname(full), { recursive: true });
      writeFileSync(full, "ok");
    }
    assert.match(checkBuiltApp(app, codesign(1)), /codesign could not verify .*signature indicates/);
    assert.deepEqual(calls.at(-1), ["codesign", "--verify", "--deep", "--strict", app]);
    assert.equal(checkBuiltApp(app, codesign(0)), null);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("the app is signed ad hoc unless a signing identity is given", () => {
  assert.deepEqual(signingEnv({}), { APPLE_SIGNING_IDENTITY: "-" });
  assert.deepEqual(signingEnv({ APPLE_SIGNING_IDENTITY: "" }), { APPLE_SIGNING_IDENTITY: "-" });
  assert.deepEqual(signingEnv({ APPLE_SIGNING_IDENTITY: "Developer ID Application: X" }), { APPLE_SIGNING_IDENTITY: "Developer ID Application: X" });
});
