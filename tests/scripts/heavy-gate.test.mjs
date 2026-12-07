import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { expandVars, heavyGate } from "../../scripts/heavy/gate.mjs";

const env = { FUYU_HEAVY_REMOTE: "off", FUYU_HEAVY_LOCAL_TESTS: "1" };

test("light commands pass", () => {
  for (const command of ["git status", "pnpm check", "cargo fmt", "cargo metadata --format-version 1", "pnpm build:exe", "pnpm test:regression settings", "pnpm verify"]) {
    assert.equal(heavyGate(command, env), null, command);
  }
});

test("raw cargo builds and tauri build are sent to the queue", () => {
  for (const command of ["cargo test --manifest-path src-tauri/Cargo.toml", "cd src-tauri && cargo build --release", "pnpm tauri build --bundles app", "cargo +1.99.1 clippy --all-targets"]) {
    assert.match(heavyGate(command, env), /pnpm heavy --/, command);
  }
});

test("queued commands pass", () => {
  assert.equal(heavyGate("pnpm heavy -- cargo test --manifest-path src-tauri/Cargo.toml > /tmp/x/log.txt 2>&1", env), null);
  assert.equal(heavyGate("node scripts/heavy/heavy.mjs --label t -- cargo test", env), null);
});

test("a private target dir is refused even when queued", () => {
  assert.match(heavyGate("CARGO_TARGET_DIR=src-tauri/target/agents-d58 pnpm heavy -- cargo test", env), /agents-d58/);
  assert.equal(heavyGate("CARGO_TARGET_DIR=/Users/a/Fuyu/src-tauri/target/agents pnpm heavy -- cargo test", env), null);
});

test("building inside a copy of the repo in a temp dir is refused", () => {
  assert.match(heavyGate("cd /private/tmp/claude-501/x/scratchpad/tree && pnpm heavy -- cargo test", env), /仓库副本/);
  assert.match(heavyGate("S=/private/tmp/claude-501/p/s/scratchpad/upd; cd $S/src; pnpm heavy -- cargo test", env), /仓库副本/);
  assert.match(heavyGate("pnpm heavy -- cargo test --manifest-path /tmp/copy/src-tauri/Cargo.toml", env), /仓库副本/);
});

test("the gate can be switched off", () => {
  assert.equal(heavyGate("cargo test", { FUYU_HEAVY_GATE: "off" }), null);
});

test("variables set in the same command are expanded", () => {
  assert.equal(expandVars("S=/tmp/a; cd $S/src && ls ${S}"), "S=/tmp/a; cd /tmp/a/src && ls /tmp/a");
});

test("with a remote runner configured, tests and type checks typed straight into the shell are sent there", () => {
  const remote = () => ({ host: "winrel" });
  for (const command of ["node --test test/**/*.test.mjs", "cd packages/plugin-base && node --test test/a.test.mjs", "node --test-isolation=none --test x.test.mjs", "pnpm test", "pnpm -C packages/plugin-base test", "pnpm --filter x run test", "pnpm check", "pnpm lint", "pnpm exec tsc -p tests/tsconfig.json", "npx tsc --noEmit", "./node_modules/.bin/tsc"]) {
    assert.match(heavyGate(command, {}, remote), /pnpm test:changed/, command);
  }
  for (const command of ["pnpm test:changed", "pnpm test:regression settings", "pnpm check:size", "pnpm tests next", "node --check x.mjs", "cat tsconfig.json", "pnpm heavy -- node --test a.test.mjs", "pnpm heavy -- pnpm exec tsc -p tests/tsconfig.json"]) {
    assert.equal(heavyGate(command, {}, remote), null, command);
  }
  assert.equal(heavyGate("node --test a.test.mjs", {}, () => null), null, "without a remote runner local tests are the only tests");
  assert.equal(heavyGate("pnpm check", { FUYU_HEAVY_LOCAL_TESTS: "1" }), null, "a session the user let run tests here runs its checks here");
  assert.match(heavyGate("node scripts/run-regression.mjs settings", {}, remote), /pnpm test:changed/, "regression pages typed without the queue go to the remote too");
  assert.equal(heavyGate("node scripts/test-changed.mjs --dry-run", {}, remote), null, "test:changed picks here and sends the run on by itself");
});

test("switching the remote off does not bring tests back to this machine", () => {
  if (process.platform === "win32") return;
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-gate-"));
  const config = path.join(dir, "remote.json");
  writeFileSync(config, JSON.stringify({ host: "winrel" }));
  try {
    assert.match(heavyGate("pnpm check", { FUYU_HEAVY_REMOTE: "off", FUYU_HEAVY_REMOTE_CONFIG: config }), /winrel/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
