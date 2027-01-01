#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { archiveOf, pinOf, protocolIn, TARGETS, versionIn } from "../../../src/fuyu/app/packaging/page/archive.mjs";
import { downloadCiBuild, startCiBuild } from "../ci-build.mjs";
import { publishRelease, sumsOf } from "../next/assets.mjs";
import { REPO } from "../next/plan.mjs";
import { nextPins, notes, planProblem, SOURCES, tagOf, WORKFLOW } from "./plan.mjs";

const root = resolve(fileURLToPath(new URL("../../..", import.meta.url)));

const { values } = parseArgs({
  options: {
    plan: { type: "boolean", default: false },
    "no-publish": { type: "boolean", default: false },
    revision: { type: "string", default: "origin/main" },
    run: { type: "string" },
    from: { type: "string" },
  },
});

function fail(message) {
  console.error(`\n✗ ${message}`);
  process.exit(1);
}

function run(command, args, { capture = false, allowFailure = false } = {}) {
  const result = spawnSync(command, args, { cwd: root, encoding: "utf8", stdio: capture ? "pipe" : "inherit", windowsHide: true });
  if (result.error) throw result.error;
  if (result.status !== 0 && !allowFailure) fail(`${command} ${args.join(" ")} failed${capture ? `: ${result.stderr.trim()}` : ""}`);
  return result;
}

const git = (...args) => run("git", args, { capture: true }).stdout.trim();

git("fetch", "--quiet", "origin", "main");
const revision = git("rev-parse", `${values.revision}^{commit}`);
if (run("git", ["merge-base", "--is-ancestor", revision, "origin/main"], { allowFailure: true }).status !== 0) fail(`${revision} is not on origin/main, so GitHub cannot build it`);
const at = (path) => git("show", `${revision}:${path}`);
const version = versionIn(at(SOURCES.manifest));
const protocol = protocolIn(at(SOURCES.page));
const pinsFile = join(root, SOURCES.pins);
const pins = JSON.parse(readFileSync(pinsFile, "utf8"));
const problem = planProblem({ version, protocol, hostProtocol: protocolIn(at(SOURCES.host)), pins });
if (problem) fail(problem);
const tag = tagOf(version);
if (run("gh", ["release", "view", tag, "--repo", REPO], { capture: true, allowFailure: true }).status === 0) fail(`the release ${tag} already exists`);

console.log(`Fuyu Next page program ${version} (protocol ${protocol}) at ${revision}\n  release: ${tag}\n  files: ${TARGETS.map((target) => archiveOf(version, target)).join(", ")}`);
if (values.plan) process.exit(0);

const dir = join(root, "src/fuyu/app/target/publish", tag);
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
const archives = TARGETS.map((target) => join(dir, archiveOf(version, target)));
if (values.from) {
  if (values.run) fail("--from and --run cannot be used together");
  for (const target of TARGETS) {
    const file = join(resolve(values.from), archiveOf(version, target));
    if (!existsSync(file)) fail(`there is no ${file}`);
    copyFileSync(file, join(dir, archiveOf(version, target)));
  }
} else {
  let runId = values.run ? Number(values.run) : null;
  let since = null;
  if (!runId) {
    const started = startCiBuild(run, { workflow: WORKFLOW, repo: REPO, revision, version });
    if (started.problem) fail(started.problem);
    since = started.since;
  }
  for (const [label, artifact] of [["Windows", `fuyu-page-windows-${version}`], ["macOS", `fuyu-page-macos-${version}`]]) {
    const trouble = downloadCiBuild(run, {
      workflow: WORKFLOW, label, repo: REPO, artifact, since, runId, revision, version, dir,
      onBuilt: (built) => { runId = built.databaseId; },
    });
    if (trouble) fail(trouble);
  }
}

const packages = TARGETS.map((target, index) => pinOf(archives[index], version, target));
const table = `${JSON.stringify(nextPins(pins, { version, protocol, packages }), null, 2)}\n`;
writeFileSync(join(dir, "pins.json"), table);
writeFileSync(join(dir, "notes.md"), notes(version));
writeFileSync(join(dir, "SHA256SUMS.txt"), sumsOf(archives));

if (values["no-publish"]) {
  console.log(`\nBuilt and checked in ${dir}. Nothing was published (--no-publish).`);
  process.exit(0);
}

const broken = publishRelease(run, {
  tag, revision, title: `Fuyu Next page program v${version}`, notesFile: join(dir, "notes.md"), files: [...archives, join(dir, "SHA256SUMS.txt")],
});
if (broken) fail(broken);
writeFileSync(pinsFile, table);
console.log(`\nPublished ${tag}: https://github.com/${REPO}/releases/tag/${tag}\nCommit ${SOURCES.pins}: the next Fuyu Next release downloads this version only once that is merged.`);
