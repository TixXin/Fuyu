import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { APP_ENGINE } from "../src/app/engines.mjs";
import { AGENT_RULES_BEGIN, VERSION, check, run } from "../src/index.mjs";
import { upgrade } from "../src/upgrade/index.mjs";
import { capture, copyFixture, editJson, gitRepo } from "./helpers.mjs";

const UNRELEASED = ">=99.0.0";
const OLD_RULES = "# Fuyu plugin\n\nRules the author wrote.\n";

function oldProject({ git = true, sdk = "^2.0.0" } = {}) {
  const dir = copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.engines.fuyu = UNRELEASED;
      pkg.devDependencies = { "fuyu-plugin": sdk, typescript: "~5.8.3" };
      pkg.fuyu.experimental = ["ui/v1", "windows/v1"];
    });
    writeFileSync(join(root, "AGENTS.md"), OLD_RULES);
  });
  if (git) gitRepo(dir).commit("old project");
  return dir;
}

const manifest = (dir) => JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));

test("upgrade brings a project from an old create-fuyu-plugin up to this SDK, and check passes on it afterwards", async () => {
  const dir = oldProject();
  const before = await check(dir);
  assert.ok(before.errors.some((issue) => issue.code === "engines"), "a floor no released Fuyu meets is what check refuses");
  const out = capture(dir);
  assert.equal(await run(["upgrade"], out.io), 0);
  const pkg = manifest(dir);
  assert.equal(pkg.devDependencies["fuyu-plugin"], `^${VERSION}`);
  assert.equal(pkg.devDependencies.typescript, "~5.8.3");
  assert.equal(pkg.engines.fuyu, APP_ENGINE, "a plugin that uses only what every plugin Fuyu has gets the template's range");
  assert.equal(pkg.fuyu.experimental, undefined, "both names graduated, so the list goes");
  const rules = readFileSync(join(dir, "AGENTS.md"), "utf8");
  assert.ok(rules.startsWith(OLD_RULES) && rules.includes(AGENT_RULES_BEGIN), "the author's text stays and the managed block is added");
  const printed = out.stdout();
  for (const step of ["(sdk)", "(agent-rules)", "(engines-floor)", "(graduated-experimental)"]) assert.ok(printed.includes(step), step);
  assert.ok(printed.indexOf("(sdk)") < printed.indexOf("(agent-rules)") && printed.indexOf("(engines-floor)") < printed.indexOf("(graduated-experimental)"), "the steps run in order");
  assert.match(printed, /next: npm install, then npm run check/);
  const after = await check(dir);
  assert.deepEqual(after.errors, []);
  assert.deepEqual(after.warnings.filter((issue) => issue.code === "not-experimental"), []);
  const again = capture(dir);
  assert.equal(await run(["upgrade", "--force"], again.io), 0);
  assert.match(again.stdout(), /is up to date with fuyu-plugin/);
});

test("--dry-run lists the same changes and writes nothing", async () => {
  const dir = oldProject();
  writeFileSync(join(dir, "notes.txt"), "work in progress\n");
  const files = () => [readFileSync(join(dir, "package.json"), "utf8"), readFileSync(join(dir, "AGENTS.md"), "utf8")];
  const before = files();
  const out = capture(dir);
  assert.equal(await run(["upgrade", "--dry-run"], out.io), 0, "a dry run writes nothing, so uncommitted work does not stop it");
  assert.deepEqual(files(), before);
  assert.match(out.stdout(), /would change/);
  assert.equal(out.stdout().split("\n").filter((line) => line.startsWith("  ")).length, 4);
  assert.match(out.stdout(), /nothing was written/);
});

test("upgrade refuses uncommitted changes and a folder outside git unless --force", async () => {
  const dirty = oldProject();
  writeFileSync(join(dirty, "notes.txt"), "work in progress\n");
  const refused = capture(dirty);
  assert.equal(await run(["upgrade"], refused.io), 1);
  assert.match(refused.stderr(), /uncommitted changes \(notes\.txt\).*--force/);
  assert.equal(manifest(dirty).engines.fuyu, UNRELEASED);
  assert.equal(await run(["upgrade", "--force"], capture(dirty).io), 0);
  assert.equal(manifest(dirty).engines.fuyu, APP_ENGINE);
  const loose = oldProject({ git: false });
  const outside = capture(loose);
  assert.equal(await run(["upgrade"], outside.io), 1);
  assert.match(outside.stderr(), /not in a git repository/);
  assert.equal(await run(["upgrade", "--force"], capture(loose).io), 0);
});

test("the SDK dependency is never lowered, and a linked or tagged one is left alone with a note", () => {
  const newer = upgrade(oldProject({ sdk: "^99.0.0" }), { sdkVersion: "2.3.0" });
  assert.equal(newer.changes.some((change) => change.step === "sdk"), false);
  assert.match(newer.notes.join("\n"), /newer than this fuyu-plugin \(2\.3\.0\)/);
  const linked = upgrade(oldProject({ sdk: "file:../fuyu/packages/plugin-cli" }), { sdkVersion: "2.3.0" });
  assert.match(linked.notes.join("\n"), /not a version range/);
  const current = upgrade(oldProject({ sdk: "^2.3.0" }), { sdkVersion: "2.3.0", dryRun: true });
  assert.deepEqual(current.changes.filter((change) => change.step === "sdk"), []);
});

test("an engines floor some released Fuyu meets is the author's choice, and migrations only touch package.json when they change it", () => {
  const dir = oldProject();
  editJson(join(dir, "package.json"), (pkg) => {
    pkg.engines.fuyu = ">=0.3.14";
    pkg.fuyu.experimental = ["someone.next/v1", "ui/v1"];
    pkg.fuyu.inject.required.push("secrets/v1");
  });
  const result = upgrade(dir, { force: true, sdkVersion: "2.0.0" });
  assert.deepEqual(result.changes.map((change) => change.step), ["agent-rules", "graduated-experimental"]);
  const pkg = manifest(dir);
  assert.equal(pkg.engines.fuyu, ">=0.3.14");
  assert.deepEqual(pkg.fuyu.experimental, ["someone.next/v1"]);
  const raised = oldProject();
  editJson(join(raised, "package.json"), (value) => value.fuyu.inject.required.push("secrets/v1"));
  upgrade(raised, { force: true });
  assert.equal(manifest(raised).engines.fuyu, ">=0.3.12-beta.2", "the new floor covers every interface package.json names");
});
