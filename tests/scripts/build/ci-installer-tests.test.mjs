import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const yml = readFileSync(new URL("../../../.github/workflows/ci.yml", import.meta.url), "utf8").replace(/\r\n/g, "\n");
const rustJob = yml.slice(yml.indexOf("\n  rust:\n"), yml.indexOf("\n  rust-macos:\n"));
const steps = rustJob.split(/\n {6}(?=- )/).slice(1);
const at = (text) => steps.findIndex((step) => step.includes(text));

test("a failed NSIS download cannot hide the Rust results, and still turns the job red", () => {
  const install = at("choco install nsis");
  const run = at("nsis-autostart.test.mjs");
  assert.ok(install !== -1 && run > install);
  for (const rust of ["cargo nextest run", "--doc", "comctl32-check.mjs", "cargo clippy"]) {
    assert.ok(at(rust) !== -1 && at(rust) < install, `${rust} runs before NSIS is installed`);
  }
  for (const step of [steps[install], steps[run]]) {
    assert.match(step, /\n {8}if: \$\{\{ !cancelled\(\)/, "it also runs when a Rust step failed");
    assert.doesNotMatch(step, /continue-on-error/);
  }
  assert.match(steps[install], /foreach \(\$attempt in 1\.\.3\)/);
  assert.match(steps[install], /\n {10}exit 1\n/);
  assert.match(steps[run], /FUYU_REQUIRE_NSIS_TEST: '1'/);
});
