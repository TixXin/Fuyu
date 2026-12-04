import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { test } from "node:test";
import { normalizeOptions, projectFiles } from "@fuyu/create-plugin";
import { OPTIONS, tempDir } from "./helpers.mjs";

const yaml = createRequire(createRequire(import.meta.resolve("@fuyu/plugin-base")).resolve("@cordisjs/include"))("yaml");
const WORKFLOW = ".github/workflows/ci.yml";

function standaloneProject() {
  const files = projectFiles(normalizeOptions({ ...OPTIONS, standalone: true, dir: "x" }));
  return { files, scripts: JSON.parse(files.get("package.json")).scripts, workflow: yaml.parse(files.get(WORKFLOW)) };
}

const runs = (job) => job.steps.flatMap((step) => (step.run ? step.run.replace(/\r/g, "").split("\n").map((line) => line.trim()).filter(Boolean) : []));
const uses = (job, action) => job.steps.find((step) => step.uses?.startsWith(`${action}@`));

function strings(value) {
  if (typeof value === "string") return [value];
  if (value && typeof value === "object") return Object.values(value).flatMap(strings);
  return [];
}

test("a project made from npm gets the CI workflow; one linked to a Fuyu checkout cannot install in CI and gets none", () => {
  assert.ok(standaloneProject().files.has(WORKFLOW));
  assert.equal(projectFiles(normalizeOptions({ ...OPTIONS, dir: "x" })).has(WORKFLOW), false);
});

test("pull requests and pushes install with npm ci on Node LTS and run the project's own scripts", () => {
  const { workflow, scripts } = standaloneProject();
  assert.ok("pull_request" in workflow.on);
  assert.deepEqual(workflow.on.push.tags, ["v*"]);
  assert.deepEqual(workflow.permissions, { contents: "read" });
  const job = workflow.jobs.check;
  assert.equal(uses(job, "actions/setup-node").with["node-version"], "lts/*");
  const commands = runs(job);
  assert.equal(commands[0], "npm ci");
  const named = commands.map((line) => /^npm run (\S+)/.exec(line)?.[1]).filter(Boolean);
  assert.deepEqual(named, ["typecheck", "lint", "check"]);
  for (const name of named) assert.ok(scripts[name], `package.json has no "${name}" script`);
  assert.ok(commands.includes("npm test --if-present"));
});

test("a v tag packs the plugin, dry-runs publish with a key made for that run and uploads the .fuyu, with no secrets", () => {
  const { workflow, scripts } = standaloneProject();
  const job = workflow.jobs.package;
  assert.match(job.if, /refs\/tags\/v/);
  assert.equal(job.needs, "check");
  const commands = runs(job);
  assert.ok(commands.includes("npm run package") && scripts.package === "fuyu-plugin pack");
  const keygen = commands.findIndex((line) => line.startsWith("npx fuyu-plugin keygen --key \"$RUNNER_TEMP/"));
  const publish = commands.findIndex((line) => line.startsWith("npx fuyu-plugin publish --dry-run --key \"$RUNNER_TEMP/"));
  assert.ok(keygen >= 0 && publish > keygen, commands.join("\n"));
  assert.equal(uses(job, "actions/upload-artifact").with.path, "build/*.fuyu");
  assert.deepEqual(strings(workflow).filter((text) => /\bsecrets\./.test(text)), []);
});

test("the tag job stops when the tag is not v plus the version in package.json", { skip: process.platform === "win32" && "the step runs in bash on ubuntu-latest" }, () => {
  const { files, workflow } = standaloneProject();
  const step = workflow.jobs.package.steps.find((item) => item.run?.includes("GITHUB_REF_NAME"));
  const dir = tempDir("tag");
  writeFileSync(join(dir, "package.json"), files.get("package.json"));
  const tagged = (tag) => spawnSync("bash", ["-e", "-c", step.run.replace(/\r/g, "")], { cwd: dir, encoding: "utf8", env: { ...process.env, GITHUB_REF_NAME: tag } });
  assert.equal(tagged("v0.1.0").status, 0);
  const wrong = tagged("v0.2.0");
  assert.equal(wrong.status, 1);
  assert.match(wrong.stdout, /the tag is v0\.2\.0 but package\.json has v0\.1\.0/i);
});
