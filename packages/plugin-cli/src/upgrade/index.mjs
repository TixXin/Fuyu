import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { compareVersions, isValidRange, minVersion } from "@fuyu/plugin-manifest";
import { AGENT_RULES_FILE, syncAgentRules } from "../agent-rules.mjs";
import { VERSION } from "../build.mjs";
import { parseManifestText } from "../manifest-text.mjs";
import { MIGRATIONS } from "./migrations.mjs";

export { MIGRATIONS };

export const SDK_PACKAGE = "fuyu-plugin";
const DEPENDENCY_FIELDS = ["devDependencies", "dependencies"];
const RULES = { added: `added the fuyu-plugin block to ${AGENT_RULES_FILE}`, updated: `updated the fuyu-plugin block in ${AGENT_RULES_FILE}` };

export class UpgradeRefused extends Error {
  constructor(message) {
    super(message);
    this.name = "UpgradeRefused";
  }
}

export function uncommitted(dir) {
  const result = spawnSync("git", ["status", "--porcelain", "--untracked-files=all", "--", "."], { cwd: dir, encoding: "utf8", windowsHide: true });
  if (result.error || result.status !== 0) return null;
  return result.stdout.split("\n").filter((line) => line.trim() !== "").map((line) => line.slice(3));
}

function refuseUnsaved(dir) {
  const files = uncommitted(dir);
  if (files === null && spawnSync("git", ["--version"], { windowsHide: true }).error) throw new UpgradeRefused("git is not installed or not on PATH, so the upgrade could not be undone: install git, or pass --force");
  if (files === null) throw new UpgradeRefused(`${dir} is not in a git repository, so the upgrade could not be undone: commit the project to git first, or pass --force`);
  if (files.length === 0) return;
  const shown = files.slice(0, 5).join(", ") + (files.length > 5 ? `, and ${files.length - 5} more` : "");
  throw new UpgradeRefused(`the project has uncommitted changes (${shown}): commit or stash them first, so the upgrade's changes can be reviewed and undone on their own, or pass --force`);
}

function sdkStep(pkg, sdkVersion) {
  const field = DEPENDENCY_FIELDS.find((name) => typeof pkg[name]?.[SDK_PACKAGE] === "string");
  if (!field) return { changes: [], notes: [`package.json has no ${SDK_PACKAGE} dependency (a project linked to a Fuyu checkout gets the SDK from there), so it was left alone`] };
  const spec = pkg[field][SDK_PACKAGE];
  const lowest = isValidRange(spec) ? minVersion(spec) : null;
  if (lowest === null) return { changes: [], notes: [`${field}.${SDK_PACKAGE} is "${spec}", not a version range, so it was left alone`] };
  const order = compareVersions(lowest, sdkVersion);
  if (order > 0) return { changes: [], notes: [`${field}.${SDK_PACKAGE} "${spec}" is newer than this ${SDK_PACKAGE} (${sdkVersion}): run npx ${SDK_PACKAGE}@latest upgrade`] };
  const next = `^${sdkVersion}`;
  if (order === 0 && spec === next) return { changes: [], notes: [] };
  pkg[field][SDK_PACKAGE] = next;
  return { changes: [`${field}.${SDK_PACKAGE} "${spec}" -> "${next}"`], notes: [], install: true };
}

function writeJson(file, original, value) {
  const indent = /^\{\r?\n([ \t]+)"/.exec(original)?.[1] ?? "  ";
  const eol = original.includes("\r\n") ? "\r\n" : "\n";
  writeFileSync(file, `${JSON.stringify(value, null, indent).replaceAll("\n", eol)}${eol}`);
}

export function upgrade(dir, options = {}) {
  const root = resolve(dir);
  const appKey = options.appKey ?? "fuyu";
  const dryRun = Boolean(options.dryRun);
  const file = join(root, "package.json");
  if (!existsSync(file)) throw new UpgradeRefused(`there is no package.json in ${root}`);
  if (!dryRun && !options.force) refuseUnsaved(root);
  const original = readFileSync(file, "utf8");
  const pkg = parseManifestText(original);
  const before = JSON.stringify(pkg);
  const changes = [];
  const notes = [];
  const sdk = sdkStep(pkg, options.sdkVersion ?? VERSION);
  changes.push(...sdk.changes.map((summary) => ({ step: "sdk", file: "package.json", summary })));
  notes.push(...sdk.notes);
  const rules = syncAgentRules(root, { dryRun });
  if (RULES[rules.status]) changes.push({ step: "agent-rules", file: AGENT_RULES_FILE, summary: RULES[rules.status] });
  if (rules.status === "damaged") notes.push(`${AGENT_RULES_FILE} was left alone: its fuyu-plugin block needs one BEGIN and one END marker, in that order`);
  const project = { dir: root, appKey, pkg };
  for (const migration of options.migrations ?? MIGRATIONS) {
    changes.push(...migration.run(project).map((summary) => ({ step: migration.id, file: migration.file, summary })));
  }
  if (!dryRun && JSON.stringify(pkg) !== before) writeJson(file, original, pkg);
  return { dir: root, name: pkg.name ?? null, sdkVersion: options.sdkVersion ?? VERSION, dryRun, changes, notes, install: Boolean(sdk.install) };
}
