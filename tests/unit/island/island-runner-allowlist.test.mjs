import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { RUNNER_REGS_BY_ROOT } from "../../../src/desktop/ui/windows/island/slots/runnerManifest.ts";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const ALLOWLIST_PATH = "scripts/check/island-runner-allowlist.json";
const { runners: ALLOWED } = JSON.parse(readFileSync(join(ROOT, ALLOWLIST_PATH), "utf8"));
const SLOT = String.raw`defineSlot(?:<[^(]*>)?\(\s*["']island\.runner/v1["']\s*\)`;

function registrations(source) {
  const handles = [...source.matchAll(new RegExp(String.raw`(?:const|let)\s+(\w+)\s*=\s*${SLOT}`, "g"))].map((match) => match[1]);
  const targets = [SLOT, ...handles.map((name) => String.raw`\b${name}`)];
  return targets.flatMap((target) => {
    const adds = [...source.matchAll(new RegExp(String.raw`${target}\s*\.add\(`, "g"))];
    return adds.map((add) => source.slice(add.index + add[0].length).match(/^\s*\{\s*id:\s*["']([^"']+)["']/)?.[1] ?? null);
  });
}

function sources() {
  return readdirSync(join(ROOT, "src/desktop/ui"), { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && /\.(tsx?|mts|mjs)$/.test(entry.name))
    .map((entry) => join(entry.parentPath, entry.name))
    .filter((path) => !/[\\/](dist|node_modules)[\\/]/.test(path) && !/[\\/]windows[\\/]island[\\/]slots[\\/]runnerBuiltins\.ts$/.test(path))
    .map((path) => readFileSync(path, "utf8"))
    .filter((source) => source.includes("island.runner/v1"));
}

test("the scan sees both ways a runner is registered, and one it cannot name", () => {
  assert.deepEqual(registrations('const slot = defineSlot<Props>("island.runner/v1");\nslot.add({ id: "a.runner", component: A }, OWNER);\nother.add({ id: "b" });'), ["a.runner"]);
  assert.deepEqual(registrations('defineSlot("island.runner/v1").add({ id: "c.runner", component: C });'), ["c.runner"]);
  assert.deepEqual(registrations('const slot = defineSlot("island.runner/v1");\nslot.add(item);'), [null]);
});

test("no new background logic moves into the island window", () => {
  const found = sources().flatMap(registrations);
  assert.ok(!found.includes(null), "Register island.runner/v1 items with a literal id, so this check can see them.");
  assert.deepEqual(found.filter((id) => !ALLOWED.includes(id)), [], `The island window will be closable, so background logic belongs in src/desktop/tauri/src/kernel/ or the plugin host (docs/architecture/headless-kernel-plan.md), not in island.runner/v1.`);
  assert.deepEqual(ALLOWED.filter((id) => !found.includes(id)), [], `These runners are gone, remove them from ${ALLOWLIST_PATH}.`);
  const manifestIds = Object.values(RUNNER_REGS_BY_ROOT).flatMap((regs) => regs.map((reg) => reg.id));
  assert.deepEqual(manifestIds.filter((id) => !ALLOWED.includes(id)), [], `runnerManifest contains ids outside ${ALLOWLIST_PATH}.`);
});

test("the allowlist is sorted and has no duplicates", () => {
  assert.deepEqual(ALLOWED, [...new Set(ALLOWED)].sort());
});
