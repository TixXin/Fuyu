import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { changedFiles, matchingPrebuild, OUTSIDE_INSTALLER, shipsInInstaller } from "../../../scripts/release/prebuild.mjs";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const RELATIVE = /(?:from\s*|import\s*\(\s*|import\s+|url\(\s*|include_(?:str|bytes)!\(\s*)(['"])(\.{1,2}\/[^'"]+)\1/g;
const GLOB = /import\.meta\.glob(?:<[^>]*>)?\(\s*(['"])\/([^'"]+)\1/g;

const record = { version: "0.3.17-beta.4", revision: "d289f84e4", tree: "t-pr", windows: 48591561988, mac: 48591562001 };

test("the docs-only commit that sank the v0.3.17-beta.4 prebuild no longer does", () => {
  const changed = ["docs/assets/community/wechat-qr.png", "docs/assets/community/groups.json"];
  assert.equal(matchingPrebuild(record, { version: "0.3.17-beta.4", tree: "t-merge", changed }), record);
  assert.equal(matchingPrebuild(record, { version: "0.3.17-beta.4", tree: "t-merge", changed: [...changed, "tests/unit/x.test.mjs", ".claude/skills/fuyu-release/SKILL.md"] }), record);
});

test("a change the installer ships still throws the prebuild away", () => {
  for (const path of ["docs/releases/v0.3.17-beta.4.md", "docs/assets/logo/app-icon.svg", "src/desktop/ui/main.tsx", "src/desktop/tauri/Cargo.toml", "package.json", "pnpm-lock.yaml", "scripts/vite/release-dates.mjs", ".github/workflows/release-macos.yml", "plugins/v3/official/weather/package.json", "packages/plugin-base/src/client/shims/ui.js"]) {
    assert.equal(shipsInInstaller(path), true, path);
    assert.equal(matchingPrebuild(record, { version: "0.3.17-beta.4", tree: "t-merge", changed: ["docs/README.md", path] }), null, path);
  }
  assert.equal(matchingPrebuild(record, { version: "0.3.17-beta.4", tree: "t-merge", changed: null }), null, "the diff could not be read");
  assert.equal(matchingPrebuild(record, { version: "0.3.18", tree: "t-pr" }), null);
});

test("a change to the unreleased rewrite keeps the prebuild", () => {
  const changed = ["src/fuyu/app/kernel/src/lib.rs", "src/fuyu/plugins/todos/Cargo.toml"];
  assert.equal(matchingPrebuild(record, { version: "0.3.17-beta.4", tree: "t-merge", changed }), record);
});

test("the diff lists both ends of a rename and keeps non-ASCII paths readable", () => {
  const asked = [];
  const run = (command, args) => {
    asked.push([command, ...args]);
    return { status: 0, stdout: "docs/assets/community/微信群.png\nsrc/desktop/ui/old.ts\n\n", stderr: "" };
  };
  assert.deepEqual(changedFiles(run, "d289f84e4"), ["docs/assets/community/微信群.png", "src/desktop/ui/old.ts"]);
  assert.deepEqual(asked, [["git", "-c", "core.quotePath=false", "diff", "--name-only", "--no-renames", "d289f84e4", "HEAD"]]);
  assert.equal(changedFiles(() => ({ status: 128, stdout: "", stderr: "bad revision" }), "gone"), null);
});

function sourceFiles(dir, found = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name !== "target" && entry.name !== "node_modules") sourceFiles(path, found);
    } else if (/\.(tsx?|mts|mjs|js|css|rs)$/.test(entry.name)) found.push(path);
  }
  return found;
}

test("every file the app build pulls in from docs, tests or .claude counts as shipped", () => {
  const pulled = new Set();
  for (const dir of ["src/desktop/ui", "src/desktop/tauri/src", "src/desktop/tauri/crates", "scripts/vite"]) {
    for (const file of sourceFiles(join(ROOT, dir))) {
      const text = readFileSync(file, "utf8");
      for (const [, , specifier] of text.matchAll(RELATIVE)) pulled.add(relative(ROOT, resolve(dirname(file), specifier)).replaceAll("\\", "/"));
      for (const [, , path] of text.matchAll(GLOB)) pulled.add(path);
    }
  }
  const outside = [...pulled].filter((path) => OUTSIDE_INSTALLER.some((prefix) => path.startsWith(prefix)));
  assert.ok(outside.includes("docs/assets/logo/app-icon.svg") && outside.includes("docs/releases/v*.md"), `the scan found ${outside.join(", ")}`);
  for (const path of outside) assert.equal(shipsInInstaller(path), true, `${path} is built into the app, so a change to it must invalidate the prebuild`);
});
