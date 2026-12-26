import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const ALLOWLIST = JSON.parse(readFileSync(join(ROOT, "scripts/check/feature-boundary-allowlist.json"), "utf8"));
const IMPORT = /(?:(?:import|export)\s[^'";]*?from\s*|import\s*\(\s*|import\s+)(['"])(\.{1,2}\/[^'"]+)\1/g;
const EXTENSIONS = ["", ".ts", ".tsx", ".mts", ".mjs", ".js", "/index.ts", "/index.tsx"];

function sourceFiles(dir, found = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory() && entry.name !== "target" && entry.name !== "node_modules") sourceFiles(path, found);
    else if (/\.(tsx?|mts|mjs|js|css)$/.test(entry.name)) found.push(path);
  }
  return found;
}

function resolveImport(from, specifier) {
  const base = resolve(dirname(from), specifier);
  for (const extension of EXTENSIONS) {
    const path = base + extension;
    if (existsSync(path) && statSync(path).isFile()) return path;
  }
  return null;
}

const repoPath = (path) => relative(ROOT, path).replaceAll("\\", "/");
const featureOf = (path) => path.match(/^src\/desktop\/ui\/features\/([^/]+)\//)?.[1] ?? null;
const sharedLayer = (path) => /^src\/(lib|components|utils)\//.test(path);
const PLATFORM = "plugin-kernel";
const SHELL_READS = new Set([PLATFORM]);
const isShell = (path) => path.startsWith("src/desktop/ui/windows/island/");

function crossings() {
  const features = [];
  const shared = [];
  const windows = [];
  const island = [];
  for (const file of sourceFiles(join(ROOT, "src"))) {
    const from = repoPath(file);
    for (const match of readFileSync(file, "utf8").matchAll(IMPORT)) {
      const target = resolveImport(file, match[2]);
      if (!target) continue;
      const to = repoPath(target);
      if (featureOf(from) && to.startsWith("src/desktop/ui/windows/")) windows.push(`${from} -> ${to}`);
      const toFeature = featureOf(to);
      if (!toFeature) continue;
      if (isShell(from) && !SHELL_READS.has(toFeature)) island.push(`${from} -> ${to}`);
      const fromFeature = featureOf(from);
      if (fromFeature && toFeature !== PLATFORM && fromFeature !== toFeature) features.push(`${from} -> ${to}`);
      else if (sharedLayer(from)) shared.push(`${from} -> ${to}`);
    }
  }
  return { features: [...new Set(features)].sort(), shared: [...new Set(shared)].sort(), windows: [...new Set(windows)].sort(), island: [...new Set(island)].sort() };
}

function compare(kind, found, allowed) {
  const extra = found.filter((edge) => !allowed.includes(edge));
  const gone = allowed.filter((edge) => !found.includes(edge));
  assert.deepEqual(extra, [], `${kind}: new imports across the boundary. Go through a service, or lift the shared code into src/desktop/ui/lib, src/desktop/ui/components or src/utils.`);
  assert.deepEqual(gone, [], `${kind}: these imports are gone, remove them from scripts/check/feature-boundary-allowlist.json.`);
}

test("a feature does not import another feature, except what the allowlist still holds", () => {
  compare("features", crossings().features, ALLOWLIST.features);
});

test("src/desktop/ui/lib, src/desktop/ui/components and src/desktop/ui/utils do not import features, except what the allowlist still holds", () => {
  compare("shared", crossings().shared, ALLOWLIST.shared);
});

test("a feature does not import a window", () => {
  assert.deepEqual(crossings().windows, [], "Features sit below the windows: take slot handles from src/desktop/ui/features/plugin-kernel, and move what a window shares into src/desktop/ui/lib or src/components.");
});

test("the allowlist is sorted and has no duplicates", () => {
  for (const kind of ["features", "shared"]) {
    assert.deepEqual(ALLOWLIST[kind], [...new Set(ALLOWLIST[kind])].sort(), kind);
  }
});

test("the island shell imports no feature besides the plugin kernel", () => {
  assert.deepEqual(crossings().island, [], "The shell reads what features contribute: register a slot item or a runner in src/desktop/ui/features/<feature>/plugin/ instead.");
});

test("every removedBy entry names an edge the allowlist still holds and a task that is still open", () => {
  const held = new Set([...ALLOWLIST.features, ...ALLOWLIST.shared]);
  for (const [edge, task] of Object.entries(ALLOWLIST.removedBy ?? {})) {
    assert.ok(held.has(edge), `removedBy names an edge that is not in the allowlist: ${edge}`);
    const group = task.match(/^[A-Z]+/)?.[0] ?? "";
    assert.ok(existsSync(join(ROOT, "docs/tasks", group, `${task}.md`)), `${task} is done or missing, but ${edge} is still allowed: remove the import or name the task that will`);
  }
});

const FORBIDDEN_RUST_DEPS = /^(?:tauri(?:$|[-_])|wry$|tao$)/;
const NON_TAURI_CRATES = [
  { name: "fuyu-base", manifest: "src/desktop/tauri/crates/fuyu-base/Cargo.toml" },
  { name: "fuyu-platform", manifest: "src/desktop/tauri/crates/fuyu-platform/Cargo.toml" },
  { name: "fuyu-kernel", manifest: "src/desktop/tauri/crates/fuyu-kernel/Cargo.toml" },
];
const CARGO_LOCK = "src/desktop/tauri/Cargo.lock";

function directManifestDeps(tomlText) {
  const deps = new Set();
  let inDeps = false;
  for (const rawLine of tomlText.split(/\r?\n/)) {
    const line = rawLine.replace(/#.*$/, "").trim();
    if (!line) continue;
    if (line.startsWith("[")) {
      inDeps = /^\[(?:target\.[^[\]]+\.)?(?:dev-|build-)?dependencies(?:\.[^\]]+)?\]$/.test(line);
      const sub = /^\[(?:target\.[^[\]]+\.)?(?:dev-|build-)?dependencies\.([A-Za-z0-9_-]+)\]$/.exec(line);
      if (sub) deps.add(sub[1]);
      continue;
    }
    if (!inDeps) continue;
    const match = /^([A-Za-z0-9_-]+)\s*=/.exec(line);
    if (match) deps.add(match[1]);
  }
  return [...deps].sort();
}

function lockGraph(lockText) {
  const graph = new Map();
  for (const block of lockText.replace(/\r\n/g, "\n").split(/\n\[\[package\]\]\n/).slice(1)) {
    const name = /^name = "([^"]+)"/m.exec(block)?.[1];
    if (!name) continue;
    const depsBlock = /^dependencies = \[\n([\s\S]*?)\n\]/m.exec(block)?.[1] ?? "";
    const deps = [...depsBlock.matchAll(/"([^"\s]+)/g)].map((match) => match[1]);
    const prev = graph.get(name) ?? new Set();
    for (const dep of deps) prev.add(dep);
    graph.set(name, prev);
  }
  return graph;
}

function transitiveDeps(graph, rootName) {
  const visited = new Set();
  const stack = [...(graph.get(rootName) ?? [])];
  while (stack.length > 0) {
    const cur = stack.pop();
    if (visited.has(cur)) continue;
    visited.add(cur);
    for (const next of graph.get(cur) ?? []) stack.push(next);
  }
  return visited;
}

test("fuyu-base, fuyu-platform and fuyu-kernel do not depend on Tauri and preserve layering", () => {
  const manifestDeps = Object.fromEntries(
    NON_TAURI_CRATES.map(({ name, manifest }) => [name, directManifestDeps(readFileSync(join(ROOT, manifest), "utf8"))]),
  );
  for (const { name } of NON_TAURI_CRATES) {
    const forbidden = manifestDeps[name].filter((dep) => FORBIDDEN_RUST_DEPS.test(dep));
    assert.deepEqual(forbidden, [], `${name} Cargo.toml must not depend on Tauri/wry/tao`);
  }
  assert.ok(!manifestDeps["fuyu-base"].includes("fuyu-platform"), "fuyu-base must not depend on fuyu-platform");
  assert.ok(!manifestDeps["fuyu-base"].includes("fuyu-kernel"), "fuyu-base must not depend on fuyu-kernel");
  assert.ok(manifestDeps["fuyu-platform"].includes("fuyu-base"), "fuyu-platform must depend on fuyu-base");
  assert.ok(!manifestDeps["fuyu-platform"].includes("fuyu-kernel"), "fuyu-platform must not depend on fuyu-kernel");
  assert.ok(manifestDeps["fuyu-kernel"].includes("fuyu-base"), "fuyu-kernel must depend on fuyu-base");

  const graph = lockGraph(readFileSync(join(ROOT, CARGO_LOCK), "utf8"));
  for (const { name } of NON_TAURI_CRATES) {
    assert.ok(graph.has(name), `${CARGO_LOCK} must contain package ${name}`);
    const closure = [...transitiveDeps(graph, name)];
    const forbidden = closure.filter((dep) => FORBIDDEN_RUST_DEPS.test(dep)).sort();
    assert.deepEqual(forbidden, [], `${name} transitive dependency closure in ${CARGO_LOCK} must not include Tauri/wry/tao`);
  }
  assert.ok(!transitiveDeps(graph, "fuyu-base").has("fuyu-platform"), "fuyu-base must not transitively depend on fuyu-platform");
  assert.ok(!transitiveDeps(graph, "fuyu-base").has("fuyu-kernel"), "fuyu-base must not transitively depend on fuyu-kernel");
  assert.ok(!transitiveDeps(graph, "fuyu-platform").has("fuyu-kernel"), "fuyu-platform must not transitively depend on fuyu-kernel");
  assert.ok(graph.get("fuyu-platform").has("fuyu-base"), "fuyu-platform must depend on fuyu-base in Cargo.lock");
  assert.ok(graph.get("fuyu-kernel").has("fuyu-base"), "fuyu-kernel must depend on fuyu-base in Cargo.lock");
});
