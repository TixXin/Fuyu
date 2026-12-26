import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { affectedPackages, COMPARED, namesOf, nextPackages, nextRuns } from "../../../scripts/check/cargo-manifest.mjs";

function tree(files) {
  const root = mkdtempSync(path.join(tmpdir(), "cargo-manifest-"));
  for (const [file, lines] of Object.entries(files)) {
    mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    writeFileSync(path.join(root, file), `${lines.join("\n")}\n`);
  }
  return root;
}

const crate = (name, ...rest) => ["[package]", `name = "${name}"`, 'version = "0.1.0"', ...rest];

function sample() {
  return tree({
    "src/fuyu/Cargo.toml": ["[workspace]", "members = [", '  "sdk/api",', '  "plugins/*",', "]", "[workspace.dependencies]", 'fuyu-api = { path = "sdk/api", version = "0.1.0" }'],
    "src/fuyu/sdk/api/Cargo.toml": crate("fuyu-api"),
    "src/fuyu/plugins/timer/Cargo.toml": crate("timer", "[dependencies]", "fuyu-api.workspace = true"),
    "src/fuyu/plugins/todos/Cargo.toml": crate("todos"),
    "src/fuyu/plugins/notes/README.md": ["a folder with no manifest yet"],
    "src/fuyu/app/Cargo.toml": ["[workspace]", 'members = ["kernel"]'],
    "src/fuyu/app/kernel/Cargo.toml": crate("app-kernel", "[dependencies]", 'fuyu-api = { path = "../../sdk/api" }'),
  });
}

test("a change to a shared package reaches everything that builds on it, in both workspaces", () => {
  const root = sample();
  try {
    const packages = nextPackages(root);
    assert.deepEqual(namesOf(packages, "next"), ["fuyu-api", "timer", "todos"]);
    const hit = affectedPackages(["src\\fuyu\\sdk\\api\\src\\lib.rs"], packages);
    assert.deepEqual([namesOf(hit, "next"), namesOf(hit, "app")], [["fuyu-api", "timer"], ["app-kernel"]]);
    assert.deepEqual(nextRuns(["src/fuyu/plugins/todos/src/lib.rs"], root).map((run) => [run.manifest, run.picks]), [["src/fuyu/Cargo.toml", ["-p", "todos"]]]);
    assert.deepEqual(namesOf(affectedPackages(["src/fuyu/app/Cargo.lock"], packages), "next"), []);
    assert.deepEqual(nextRuns(["src/fuyu/plugins/todos/README.md", "src/desktop/tauri/src/lib.rs"], root), []);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a file of the app that a test elsewhere reads brings that test along", () => {
  const root = fileURLToPath(new URL("../../..", import.meta.url));
  const reader = readFileSync(path.join(root, "src/fuyu/sdk/cli/src/local_api/find.rs"), "utf8");
  const read = [...reader.matchAll(/app\.join\("([^"]+)"\)/g)].map(([, file]) => `src/fuyu/app/${file}`);
  assert.deepEqual(Object.keys(COMPARED).sort(), read.sort());
  for (const file of read) {
    readFileSync(path.join(root, file));
    assert.ok(namesOf(affectedPackages([file], nextPackages(root)), "next").includes("fuyu-command"), file);
  }
});
