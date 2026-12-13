import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { buildCli, cliBundle, withCli } from "../../../scripts/fuyu-cli/bundle.mjs";

function fakeCargo(root, { status = 0, writes = true } = {}) {
  const calls = [];
  const run = (command, args, options = {}) => {
    calls.push({ command, args, env: options.env });
    if (command === "rustc") return { status: 0, stdout: "rustc 1.100.0\nhost: aarch64-apple-darwin\n" };
    if (writes && status === 0) {
      const release = join(options.env.CARGO_TARGET_DIR, "release");
      mkdirSync(release, { recursive: true });
      writeFileSync(join(release, "fuyu-cli.exe"), "win");
      writeFileSync(join(release, "fuyu-cli"), "mac");
    }
    return { status };
  };
  return { run, calls };
}

test("Windows ships the command as bin/fuyu.exe, away from the island's own fuyu.exe", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cli-win-"));
  const { run, calls } = fakeCargo(root);
  const staged = buildCli({ root, platform: "win32", env: {}, run });
  assert.equal(staged, join(root, "src", "desktop", "tauri", "target", "fuyu-cli", "fuyu.exe"));
  assert.equal(readFileSync(staged, "utf8"), "win");
  assert.deepEqual(calls[0].args.slice(0, 4), ["build", "--release", "-p", "fuyu-cli"]);
  assert.deepEqual(cliBundle("win32"), { resources: { "target/fuyu-cli/fuyu.exe": "bin/fuyu.exe" } });
  rmSync(root, { recursive: true, force: true });
});

test("macOS stages a sidecar named with the host triple and honours CARGO_TARGET_DIR", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cli-mac-"));
  const target = join(root, "publish-target");
  const { run, calls } = fakeCargo(root);
  const staged = buildCli({ root, platform: "darwin", env: { CARGO_TARGET_DIR: target }, run });
  assert.equal(staged, join(root, "src", "desktop", "tauri", "target", "fuyu-cli", "fuyu-cli-aarch64-apple-darwin"));
  assert.equal(readFileSync(staged, "utf8"), "mac");
  assert.equal(calls[0].env.CARGO_TARGET_DIR, target);
  assert.deepEqual(withCli({ resources: { a: "b" } }, "darwin"), { resources: { a: "b" }, externalBin: ["target/fuyu-cli/fuyu-cli"] });
  rmSync(root, { recursive: true, force: true });
});

test("a failed or missing build stops the release instead of shipping without the command", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cli-fail-"));
  assert.throws(() => buildCli({ root, platform: "win32", env: {}, run: fakeCargo(root, { status: 101 }).run }), /failed/);
  assert.throws(() => buildCli({ root, platform: "win32", env: {}, run: fakeCargo(root, { writes: false }).run }), /not built/);
  assert.ok(!existsSync(join(root, "src", "desktop", "tauri", "target", "fuyu-cli", "fuyu.exe")));
  rmSync(root, { recursive: true, force: true });
});
