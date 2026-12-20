import assert from "node:assert/strict";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  DEFAULT_REPO_ROOT,
  analyzeLeafGroups,
  createLeafChunker,
  inspectFeatureCatalog,
} from "../../../scripts/vite/leaf-chunks.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

test("DEFAULT_REPO_ROOT derives from import.meta.url rather than process.cwd()", () => {
  const prevCwd = process.cwd();
  const parentDir = path.dirname(ROOT);
  try {
    process.chdir(parentDir);
    assert.equal(path.resolve(DEFAULT_REPO_ROOT), ROOT);
    const info = inspectFeatureCatalog();
    assert.ok(info.catalog.length >= 34);
    assert.deepEqual(info.unmappedFeatureDirs, []);
    assert.deepEqual(info.missingCatalogDirs, []);
  } finally {
    process.chdir(prevCwd);
  }
});

test("inspectFeatureCatalog reconciles every features/* directory against features/builtins.json without hardcoded lists", () => {
  const info = analyzeLeafGroups(ROOT);
  assert.deepEqual(
    info.unmappedFeatureDirs,
    [],
    `new features/* directory must be registered in features/builtins.json: [${info.unmappedFeatureDirs.join(", ")}]`,
  );
  assert.deepEqual(
    info.missingCatalogDirs,
    [],
    `builtins.json root directory missing under features/: [${info.missingCatalogDirs.join(", ")}]`,
  );
  assert.deepEqual(info.namespaceLucideFiles, [], "lucide-react must use named imports so unused icons remain tree-shakeable");
  assert.ok(info.usedIconFiles.size > 150, `expected >150 resolved lucide icons including multi-alias exports, got ${info.usedIconFiles.size}`);
  assert.ok(info.pureUtilDeps.size > 0);
  assert.ok(info.desktopWidgetRoots.includes("todos"));
  assert.ok(info.desktopWidgetRoots.includes("calendar"));
  assert.ok(info.desktopWidgetRoots.includes("peripheral-battery"));
  assert.ok(info.desktopWidgetRoots.includes("file-shelf"));
  assert.ok(info.settingsRoots.includes("sync"));
});

test("createLeafChunker partitions pure lucide icon and utils leaves by window reachability and never groups features/* modules", () => {
  const info = analyzeLeafGroups(ROOT);
  const ui = `${ROOT.replace(/\\/g, "/")}/src/desktop/ui`;
  const lucide = `${ROOT.replace(/\\/g, "/")}/node_modules/lucide-react/dist/esm`;
  const sampleIcons = [...info.iconsBySourceFile.entries()];
  assert.ok(sampleIcons.length >= 3);
  const [islandFile, [islandIcon]] = sampleIcons.find(([f]) => f.includes("/windows/island/")) ?? sampleIcons[0];
  const [settingsFile, [settingsIcon]] = sampleIcons.find(([f, icons]) => f.includes("/windows/settings/") && icons[0] !== islandIcon) ?? sampleIcons[1];
  const [utilFile] = info.pureUtilDeps.keys();

  const modules = new Map([
    [`${ui}/main.tsx`, {
      isEntry: true,
      importedIds: [utilFile],
      dynamicallyImportedIds: [
        `${ui}/windows/island/IslandApp.tsx`,
        `${ui}/windows/desktop-widgets/DesktopWidgetsApp.tsx`,
        `${ui}/windows/settings/SettingsWindow.tsx`,
      ],
    }],
    [utilFile, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${ui}/windows/island/IslandApp.tsx`, { importedIds: [islandFile], dynamicallyImportedIds: [] }],
    [islandFile, { importedIds: [`${lucide}/lucide-react.mjs`], dynamicallyImportedIds: [] }],
    [`${ui}/windows/desktop-widgets/DesktopWidgetsApp.tsx`, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${ui}/windows/settings/SettingsWindow.tsx`, { importedIds: [settingsFile], dynamicallyImportedIds: [] }],
    [settingsFile, { importedIds: [`${lucide}/lucide-react.mjs`], dynamicallyImportedIds: [] }],
    [`${lucide}/lucide-react.mjs`, {
      importedIds: [`${lucide}/createLucideIcon.mjs`, `${lucide}/icons/${islandIcon}`, `${lucide}/icons/${settingsIcon}`, `${lucide}/icons/__unused_icon__.mjs`],
      dynamicallyImportedIds: [],
    }],
    [`${lucide}/createLucideIcon.mjs`, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${lucide}/icons/${islandIcon}`, { importedIds: [`${lucide}/createLucideIcon.mjs`], dynamicallyImportedIds: [] }],
    [`${lucide}/icons/${settingsIcon}`, { importedIds: [`${lucide}/createLucideIcon.mjs`], dynamicallyImportedIds: [] }],
    [`${lucide}/icons/__unused_icon__.mjs`, { importedIds: [], dynamicallyImportedIds: [] }],
  ]);

  const meta = {
    getModuleInfo: (id) => (modules.has(id) ? { id, ...modules.get(id) } : null),
    getModuleIds: () => modules.keys(),
  };
  const chunkOf = createLeafChunker(ROOT);

  assert.equal(chunkOf(`${lucide}/createLucideIcon.mjs`, meta), "lucide-core-icons");
  assert.equal(chunkOf(`${lucide}/lucide-react.mjs`, meta), undefined);
  assert.equal(chunkOf(`${lucide}/icons/__unused_icon__.mjs`, meta), undefined);
  assert.equal(chunkOf(`${lucide}/icons/${islandIcon}`, meta), islandIcon === settingsIcon ? "lucide-app-icons" : "lucide-island-icons");
  if (settingsIcon !== islandIcon) {
    assert.equal(chunkOf(`${lucide}/icons/${settingsIcon}`, meta), "lucide-settings-icons");
  }
  assert.equal(chunkOf(utilFile, meta), "utils-core");
  assert.equal(chunkOf(`${ui}/features/todos/plugin/islandState.ts`, meta), undefined);
  assert.equal(chunkOf(`${ui}/features/todos/storage.ts`, meta), undefined);
});
