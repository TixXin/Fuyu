import assert from "node:assert/strict";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { analyzeLeafGroups, createLeafChunker } from "../../../scripts/vite/leaf-chunks.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

test("analyzeLeafGroups partitions used lucide icons into disjoint sets and excludes barrels and unused icons", () => {
  const groups = analyzeLeafGroups(ROOT);
  assert.ok(groups.sharedIconFiles.size > 10);
  assert.ok(groups.otherIconFiles.size > 20);
  for (const file of groups.sharedIconFiles) {
    assert.equal(groups.otherIconFiles.has(file), false, `icon ${file} overlapped both icon chunks`);
  }

  const chunkOf = createLeafChunker(ROOT);
  assert.equal(chunkOf("/repo/node_modules/lucide-react/dist/esm/lucide-react.mjs"), undefined);
  assert.equal(chunkOf("/repo/node_modules/lucide-react/dist/esm/dynamicIconImports.mjs"), undefined);
  assert.equal(chunkOf("/repo/node_modules/lucide-react/dist/esm/icons/index.mjs"), undefined);
  assert.equal(chunkOf("/repo/node_modules/lucide-react/dist/esm/icons/__nonexistent_unused_icon__.mjs"), undefined);
  assert.equal(chunkOf("/repo/node_modules/lucide-react/dist/esm/createLucideIcon.mjs"), "lucide-shared-icons");
});

test("nonDesktopPureTs excludes desktop-widget-reachable features and all plugin slot entrypoints", () => {
  const groups = analyzeLeafGroups(ROOT);
  assert.ok(groups.nonDesktopPureTs.size > 0);
  for (const file of groups.nonDesktopPureTs) {
    assert.equal(file.endsWith(".ts"), true);
    assert.equal(/\/features\/(?:desktop-widgets|plugin-kernel|todos|calendar|timer|daily-widgets|system-widgets|claude-usage)\//.test(file), false, file);
    assert.equal(/\/plugin\/(?:owner|islandState|island|runners|line|side|overlay|widget|settings|services|widgets|page|tray)\.tsx?$/.test(file), false, file);
  }
});
