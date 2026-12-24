import assert from "node:assert/strict";
import test from "node:test";
import { buildPlan, planIsEmpty, runPlan } from "../../../scripts/regression/test-changed.mjs";

test("changed new packages are tested and linted through the queue, one workspace at a time", () => {
  const next = [{ manifest: "src/fuyu/Cargo.toml", picks: ["-p", "todos"] }];
  const plan = buildPlan({ changed: ["src/fuyu/plugins/todos/src/lib.rs"], linted: [], tests: [], pages: [], rust: null, next });
  assert.equal(planIsEmpty({ ...plan, size: [], docs: [], crates: false }), false);
  const ran = [];
  runPlan({ ...plan, size: [] }, (command, args) => {
    ran.push([command, ...args].join(" "));
    return { status: 0 };
  });
  assert.ok(ran.some((line) => line.includes("check-rust-crates.mjs")));
  assert.ok(ran.some((line) => line.endsWith("cargo test --manifest-path src/fuyu/Cargo.toml -p todos")));
  assert.ok(ran.some((line) => line.includes("cargo clippy --manifest-path src/fuyu/Cargo.toml -p todos --all-targets -- -D warnings")));
});

test("an old-only change plans nothing new", () => {
  const plan = buildPlan({ changed: ["src/desktop/tauri/src/lib.rs"], linted: [], tests: [], pages: [], rust: [] });
  assert.equal(plan.next, undefined);
  assert.equal(plan.crates, undefined);
});
