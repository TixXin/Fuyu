import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { classifyNextScope, formatNextOutputs } from "../../../scripts/ci/next-scope.mjs";
import { classifyCiScope, formatGithubOutputs, fullCiScope, isCommentOnlyPatch } from "../../../scripts/ci/scope.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const CI_YML = path.join(ROOT, ".github/workflows/ci.yml");

const DOCS_ONLY = { docs: true, frontend: false, regression: false, rust: false, rustMacos: false, mobile: false };
const FRONTEND_REG = { docs: false, frontend: true, regression: true, rust: false, rustMacos: false, mobile: false };

const printed = (scope, full = false) => `${formatGithubOutputs(scope)}\n${formatNextOutputs(classifyNextScope([], { full, root: ROOT }))}`;

function findBash() {
  const candidates = process.platform === "win32" ? ["C:\\Program Files\\Git\\bin\\bash.exe", "bash"] : ["bash"];
  for (const candidate of candidates) {
    const probe = spawnSync(candidate, ["-c", "echo ok"], { encoding: "utf8" });
    if (probe.status === 0 && probe.stdout.trim() === "ok") return candidate;
  }
  return null;
}

const CI_COMMENT_PATCH = [
  "@@ -188,7 +188,8 @@ jobs:",
  "   # macOS 适配（G1）：Mac 上暂不支持的模块用 *_unsupported.rs / unsupported.rs，这里保证它们编得过、测试能跑。",
  "-  # A release PR opened on a Mac carries the mac-verified label: pnpm release:open turns on auto-merge only after",
  "+  # A release PR opened on a Mac gets the mac-verified label: pnpm release:open turns on auto-merge only after",
  "+",
  "   rust-macos:",
].join("\n");

const CI_RUST_MACOS_PATCH = [
  "@@ -192,7 +192,7 @@ jobs:",
  "   rust-macos:",
  "     needs: scope",
  "-    if: needs.scope.outputs.rust_macos == 'true' && !contains(github.event.pull_request.labels.*.name, 'mac-verified')",
  "+    if: needs.scope.outputs.rust_macos == 'true'",
  "-    # macOS runners are scarce",
  "     runs-on: macos-latest",
].join("\n");

function extractScopeScript(yml) {
  const stepStart = yml.indexOf("      - name: Classify changed paths\n");
  assert.notEqual(stepStart, -1);
  const runMatch = yml.slice(stepStart).match(/\n        run: \|\n([\s\S]+?)\n\n/);
  assert.ok(runMatch, "expected scope step run block in ci.yml");
  return runMatch[1].split("\n").map((line) => line.replace(/^ {10}/, "")).join("\n");
}

test("a ci.yml patch that only touches comments or blank lines does not force full CI", () => {
  const full = fullCiScope();
  assert.equal(isCommentOnlyPatch(CI_COMMENT_PATCH), true);
  assert.equal(isCommentOnlyPatch(CI_COMMENT_PATCH.replace(/\n/g, "\r\n")), true);
  assert.equal(isCommentOnlyPatch(CI_RUST_MACOS_PATCH), false);
  assert.equal(isCommentOnlyPatch("+    # ${{ github.event.pull_request.title }}"), false);
  assert.equal(isCommentOnlyPatch(""), false);
  assert.equal(isCommentOnlyPatch(null), false);

  const ci = ".github/workflows/ci.yml";
  assert.deepEqual(classifyCiScope([ci], { event: "pull_request", ciPatch: CI_COMMENT_PATCH }), DOCS_ONLY);
  assert.deepEqual(classifyCiScope([ci, "docs/tasks/F/F78.md"], { event: "pull_request", ciPatch: CI_COMMENT_PATCH }), DOCS_ONLY);
  assert.deepEqual(classifyCiScope([ci, "src/desktop/ui/App.tsx"], { event: "pull_request", ciPatch: CI_COMMENT_PATCH }), FRONTEND_REG);
  assert.deepEqual(classifyCiScope([ci, "scripts/ci/scope.mjs"], { event: "pull_request", ciPatch: CI_COMMENT_PATCH }), full);

  assert.deepEqual(classifyCiScope([ci], { event: "pull_request", ciPatch: CI_RUST_MACOS_PATCH }), full);
  assert.deepEqual(classifyCiScope([ci], { event: "pull_request", ciPatch: "" }), full);
  assert.deepEqual(classifyCiScope([ci], { event: "pull_request" }), full);
  assert.deepEqual(classifyCiScope([ci], { event: "schedule", ciPatch: CI_COMMENT_PATCH }), full);
});

test("ci.yml scope step passes the ci.yml patch from the PR files API to scope.mjs", (t) => {
  const bash = findBash();
  if (!bash || spawnSync(bash, ["-c", "command -v jq"]).status !== 0) {
    t.skip("bash with jq not available");
    return;
  }
  const yml = readFileSync(CI_YML, "utf8").replace(/\r\n/g, "\n");
  const script = extractScopeScript(yml);
  const tmp = mkdtempSync(path.join(os.tmpdir(), "fuyu-ci-scope-step-"));
  try {
    const bin = path.join(tmp, "bin");
    mkdirSync(bin);
    writeFileSync(path.join(bin, "gh"), '#!/usr/bin/env bash\ncat "$FAKE_GH_JSON"\n', { encoding: "utf8", mode: 0o755 });
    const run = (files) => {
      const json = path.join(tmp, "api.json");
      writeFileSync(json, files.map((page) => JSON.stringify(page)).join("\n"), "utf8");
      const output = path.join(tmp, "github-output.txt");
      writeFileSync(output, "", "utf8");
      const res = spawnSync(bash, ["-e", "-c", script], {
        cwd: ROOT,
        encoding: "utf8",
        env: {
          ...process.env,
          PATH: `${bin}${path.delimiter}${process.env.PATH}`,
          FAKE_GH_JSON: json,
          RUNNER_TEMP: tmp,
          GITHUB_OUTPUT: output,
          GITHUB_REPOSITORY: "owner/repo",
          EVENT: "pull_request",
          PR: "1",
        },
      });
      assert.equal(res.status, 0, `${res.stdout}\n${res.stderr}`);
      return readFileSync(output, "utf8").replace(/\r\n/g, "\n").trim();
    };
    const ciFile = (patch, status = "modified") => ({ filename: ".github/workflows/ci.yml", status, patch });
    const docFile = { filename: "docs/tasks/F/F78.md", status: "modified", patch: "@@ -1 +1 @@\n-a\n+b" };

    assert.equal(run([[ciFile(CI_COMMENT_PATCH)], [docFile]]), printed(DOCS_ONLY));
    assert.equal(run([[ciFile(CI_RUST_MACOS_PATCH), docFile]]), printed(fullCiScope(), true));
    assert.equal(run([[{ ...ciFile(CI_COMMENT_PATCH, "renamed"), previous_filename: ".github/workflows/old.yml" }]]), printed(fullCiScope(), true));
    assert.equal(run([[{ filename: ".github/workflows/ci.yml", status: "modified" }]]), printed(fullCiScope(), true));
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});
