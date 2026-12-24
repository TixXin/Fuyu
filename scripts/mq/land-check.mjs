import { execFileSync, spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { mainCheckout, targetDir } from "../build/build-dirs.mjs";
import { backgroundBuildEnv, lowerPriority } from "../build/build-load.mjs";
import { pruneMainTarget } from "../build/prune-build-cache.mjs";
import { CHANGE_BASE_ENV, changesSince } from "../heavy/changeBase.mjs";
import { nextRuns } from "../check/cargo-manifest.mjs";
import { checkLandingReleaseNotes } from "../check/check-release-notes.mjs";
import { readVersion, VERSION_FILES, writeVersion } from "../release/versions.mjs";

const RUST_INPUTS = ["src/desktop/tauri/", "plugins/"];

const CHECKED_DOCS = ["docs/plugins/services-and-slots.md"];

const DOCS_ASSETS = [
  "docs/assets/readme/contributors.svg",
  "docs/assets/readme/plugin-coauthors.json",
];

const DOCS_CHECKS = ["pnpm run check:tasks", "pnpm run check:doc-links", "pnpm run check:doc-index", "pnpm run check:doc-paths", "node --test tests/scripts/release/readme-contributors.test.mjs"];

const MAIN = "origin/main";

const MAX_PASSES = 40;

const ATTRIBUTION = /^(Co-Authored-By: Claude|🤖 Generated with \[Claude Code\])/im;

export function attributedCommits(commits, ownEmail = "") {
  const own = ownEmail.trim().toLowerCase();
  return commits
    .filter(({ author = "" }) => !own || author.trim().toLowerCase() === own)
    .filter(({ body }) => ATTRIBUTION.test(body))
    .map(({ subject }) => subject);
}

export function needsRust(files, versionOnly = () => false) {
  return files.some((file) => RUST_INPUTS.some((prefix) => file.startsWith(prefix)) && !versionOnly(file));
}

export function versionOnlyChange(file, before, after) {
  const kind = Object.keys(VERSION_FILES).find((key) => VERSION_FILES[key] === file);
  if (!kind || before === null || after === null) return false;
  const normalize = (text) => text.replace(/\r\n/g, "\n");
  const version = readVersion(kind, after);
  if (version === null || readVersion(kind, before) === null) return false;
  return normalize(writeVersion(kind, before, version)) === normalize(after);
}

const isDocFile = (file) => (file.endsWith(".md") && !CHECKED_DOCS.includes(file)) || DOCS_ASSETS.includes(file);

export function docsOnly(files) {
  return files.length > 0 && files.every(isDocFile);
}

export function releaseBumpOnly(files, versionOnly = () => false) {
  const isVersion = (file) => Object.values(VERSION_FILES).includes(file) && versionOnly(file);
  return files.some(isVersion) && files.every((file) => isDocFile(file) || isVersion(file));
}

export function checksFor(files, versionOnly = () => false) {
  if (files && docsOnly(files)) return { frontend: "docs", rust: false };
  if (files && releaseBumpOnly(files, versionOnly)) return { frontend: "release", rust: false };
  return { frontend: "full", rust: !files || needsRust(files, versionOnly) };
}

export function versionMismatch(read = (file) => readFileSync(file, "utf8")) {
  const found = Object.entries(VERSION_FILES).map(([kind, file]) => [file, readVersion(kind, read(file))]);
  const first = found[0][1];
  return first && found.every(([, version]) => version === first)
    ? null
    : `version fields disagree: ${found.map(([file, version]) => `${file}=${version}`).join(", ")}`;
}

export function recordPass(passes, tree, kinds, now = Date.now()) {
  const next = { ...passes, [tree]: { ...passes[tree], ...Object.fromEntries(kinds.map((kind) => [kind, now])) } };
  const newest = (key) => Math.max(...Object.values(next[key]));
  const trees = Object.keys(next).sort((a, b) => newest(b) - newest(a));
  return Object.fromEntries(trees.slice(0, MAX_PASSES).map((key) => [key, next[key]]));
}

function git(args) {
  return execFileSync("git", args, { encoding: "utf8" }).trim();
}

function versionBumpOnly(file, base) {
  let before = null;
  let after = null;
  try {
    before = git(["show", `${base}:${file}`]);
    after = readFileSync(file, "utf8").trim();
  } catch {
    return false;
  }
  return versionOnlyChange(file, before, after);
}

function cleanTree() {
  try {
    return git(["status", "--porcelain", "--untracked-files=no"]) ? null : git(["rev-parse", "HEAD^{tree}"]);
  } catch {
    return null;
  }
}

function passesFile() {
  return path.join(path.resolve(git(["rev-parse", "--git-common-dir"])), "land-check-passes.json");
}

function readPasses() {
  try {
    return JSON.parse(readFileSync(passesFile(), "utf8"));
  } catch {
    return {};
  }
}

function run(command, env = {}) {
  console.log(`[land-check] ${command}`);
  return spawnSync(command, { shell: true, stdio: "inherit", env: { ...process.env, [CHANGE_BASE_ENV]: undefined, ...env } }).status ?? 1;
}

function landingCommits(base) {
  try {
    return git(["log", `${base}..HEAD`, "--format=%ae%x1f%s%x1f%B%x1e"])
      .split("").map((entry) => entry.trim()).filter(Boolean)
      .map((entry) => {
        const [author, subject, body] = entry.split("");
        return { author, subject, body };
      });
  } catch {
    return [];
  }
}

function ownEmail() {
  try {
    return git(["config", "user.email"]).trim();
  } catch {
    return "";
  }
}

function testNext(files) {
  for (const { manifest, target, picks } of nextRuns(files ?? [], process.cwd())) {
    const env = { CARGO_TARGET_DIR: path.join(mainCheckout(), target, "agents"), ...backgroundBuildEnv() };
    if (run(`cargo test --manifest-path ${manifest} ${picks.join(" ")}`, env) !== 0) return 1;
  }
  return 0;
}

function main(args = []) {
  lowerPriority("land-check");
  const light = args.includes("--light");
  const since = changesSince(process.env[CHANGE_BASE_ENV]?.trim() || MAIN);
  if (since.problem && !light) {
    console.error(`[land-check] ${since.problem}，算不出这一批改了什么，不当成没有改动。先提交要验的改动；都合入了就不用验。`);
    return 1;
  }
  const base = since.base ?? MAIN;
  const { files } = since;
  if (!light) console.log(`[land-check] ${files.length} files changed since ${base.slice(0, 9)}`);
  const attributed = attributedCommits(landingCommits(base), ownEmail());
  if (attributed.length) {
    console.error(`[land-check] remove the Claude attribution lines from: ${attributed.join("; ")}`);
    return 1;
  }
  if (run(`node scripts/tasks/tasks.mjs landing ${base}`) !== 0) return 1;
  for (const line of checkLandingReleaseNotes(`${base}..HEAD`).lines) console.log(line);
  const { frontend, rust } = checksFor(files, (file) => versionBumpOnly(file, base));
  const tree = cleanTree();
  const passed = tree ? readPasses()[tree] ?? {} : {};
  const record = (kind) => {
    if (tree) writeFileSync(passesFile(), JSON.stringify(recordPass(readPasses(), tree, [kind]), null, 2));
  };

  if (frontend === "docs") {
    console.log("[land-check] only Markdown docs changed; running the doc checks");
    for (const command of DOCS_CHECKS) if (run(command) !== 0) return 1;
    return 0;
  }
  if (frontend === "release") {
    console.log("[land-check] a release bump (only the app version and Markdown); running the doc and version checks");
    const mismatch = versionMismatch();
    if (mismatch) {
      console.error(`[land-check] ${mismatch}; set them together with pnpm release:version`);
      return 1;
    }
    for (const command of DOCS_CHECKS) if (run(command) !== 0) return 1;
    return 0;
  }
  if (light) {
    console.log("[land-check] pnpm check and cargo test are left to CI's check on the pull request; run pnpm verify to run them here");
    return 0;
  }
  if (passed.check) {
    console.log(`[land-check] tree ${tree.slice(0, 10)} already passed pnpm check; not running it again`);
  } else {
    if (run("pnpm check") !== 0) return 1;
    record("check");
  }
  if (testNext(files) !== 0) return 1;
  if (!rust) {
    console.log("[land-check] no Rust inputs changed; skipping cargo test");
    return 0;
  }
  if (passed.cargo) {
    console.log(`[land-check] tree ${tree.slice(0, 10)} already passed cargo test; not running it again`);
    return 0;
  }
  const target = process.env.CARGO_TARGET_DIR ?? targetDir(mainCheckout(), "agents");
  if (run("cargo test --manifest-path src/desktop/tauri/Cargo.toml", { CARGO_TARGET_DIR: target, ...backgroundBuildEnv() }) !== 0) return 1;
  record("cargo");
  pruneMainTarget();
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv.slice(2)));
}
