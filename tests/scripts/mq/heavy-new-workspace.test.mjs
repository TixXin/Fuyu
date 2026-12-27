import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { heavyGate } from "../../../scripts/heavy/gate.mjs";
import { run } from "../../../scripts/heavy/heavy.mjs";
import { laneOf, targetRootOf } from "../../../scripts/heavy/queue.mjs";
import { classifyJob } from "../../../scripts/heavy/resources.mjs";

const real = (dir) => dir;
const cwd = path.resolve("/runner/wt/1");

test("each workspace builds into its own folder, so they do not wait for or overwrite one another", () => {
  const root = (manifest) => targetRootOf(["cargo", "test", "--manifest-path", manifest], {}, { cwd, real });
  assert.equal(root("src/fuyu/Cargo.toml"), path.join(cwd, "src/fuyu/target"));
  assert.equal(root("src/fuyu/app/Cargo.toml"), path.join(cwd, "src/fuyu/app/target"));
  assert.equal(root("src/desktop/tauri/Cargo.toml"), path.join(cwd, "src/desktop/tauri/target"));
  assert.equal(laneOf(["cargo", "build", "--manifest-path", "/elsewhere/spike/Cargo.toml"], {}, { cwd }), "target:debug");
});

test("the runner sets the new folder for new manifests and leaves outside ones to cargo", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-new-"));
  const env = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off", FUYU_CARGO_TARGET_ROOT: path.join(dir, "old", "target") };
  const targetFor = (manifest) => {
    let spawned = null;
    run(["--", "cargo", "test", "--manifest-path", manifest], env, { afterJob: () => {}, room: () => true, log: () => {}, spawn: (_cmd, _args, options) => { spawned = options.env; return { status: 0 }; } });
    return spawned.CARGO_TARGET_DIR;
  };
  try {
    assert.equal(targetFor("src/fuyu/app/Cargo.toml"), path.resolve("src/fuyu/app/target/agents"));
    assert.equal(targetFor(path.join(dir, "spike", "Cargo.toml")), undefined);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("fuyu plugin build and dev are queued like a one-package cargo build", () => {
  const env = { FUYU_HEAVY_REMOTE: "off" };
  assert.match(heavyGate("fuyu plugin build src/fuyu/plugins/todos", env), /pnpm heavy --/);
  assert.match(heavyGate("./bin/fuyu.exe plugin dev", env), /pnpm heavy --/);
  assert.equal(heavyGate("pnpm heavy -- fuyu plugin build .", env), null);
  assert.equal(heavyGate("fuyu plugin new todos", env), null);
  assert.equal(classifyJob(["fuyu", "plugin", "build", "."]).cpu, 3);
});
