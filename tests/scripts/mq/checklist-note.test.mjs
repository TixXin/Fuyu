import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { manifestBlock } from "../../../scripts/mq/checkCommit.mjs";
import { checklistBlock } from "../../../scripts/mq/checklistNote.mjs";

const OLD = ["src/desktop/tauri/src/system_levels/mod.rs"];

test("a fix to the old app has to update a behaviour list or say why not", () => {
  assert.match(checklistBlock("fix(system-levels): keep muted\n", OLD), /清单不用改/);
  assert.match(checklistBlock("fix: x\n\n# 清单不用改：这行是注释\n", OLD), /清单不用改/);
  assert.equal(checklistBlock("fix: x\n\n清单不用改：新版没有网页\n", OLD), null);
  assert.equal(checklistBlock("fix: x\n", [...OLD, "docs/architecture/rust-rewrite/capture-ai-media.md"]), null);
  assert.equal(checklistBlock("fix: x\n", [...OLD, "src/fuyu/plugins/system-indicators/CHECKLIST.md"]), null);
  assert.equal(checklistBlock("fix(weather): x\n", ["plugins/v3/official/weather/server.mjs", "docs/architecture/rust-rewrite/checklists/weather.md"]), null);
  assert.match(checklistBlock("fix: x\n", [...OLD, "docs/architecture/rust-rewrite/features.md"]), /清单不用改/);
});

test("features, and fixes that leave the old product code alone, are not held up", () => {
  assert.equal(checklistBlock("feat(island): x\n", OLD), null);
  assert.equal(checklistBlock("fix(mq): x\n", ["scripts/mq/land.mjs", "tests/unit/system/a.test.mjs"]), null);
  assert.equal(checklistBlock("fix(tauri): flaky\n", ["src/desktop/tauri/crates/fuyu-kernel/src/a/tests.rs", "src/desktop/tauri/AGENTS.md"]), null);
});

test("a broken new manifest is stopped at commit time, and a machine without cargo is let through", () => {
  const root = mkdtempSync(path.join(tmpdir(), "manifest-block-"));
  try {
    mkdirSync(path.join(root, "src/fuyu"), { recursive: true });
    writeFileSync(path.join(root, "src/fuyu/Cargo.toml"), "[workspace]\n");
    const touched = ["src/fuyu/plugins/todos/Cargo.toml"];
    assert.match(manifestBlock(root, touched, () => ({ status: 101, stderr: "error: failed to parse manifest" })), /failed to parse/);
    assert.equal(manifestBlock(root, touched, () => ({ status: 0 })), null);
    assert.equal(manifestBlock(root, touched, () => ({ status: null, error: { code: "ENOENT" } })), null);
    assert.equal(manifestBlock(root, ["src/desktop/tauri/Cargo.toml"], () => assert.fail("old manifests are not checked")), null);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
