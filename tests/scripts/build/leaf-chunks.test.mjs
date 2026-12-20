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

test("createLeafChunker partitions lucide/utils leaves and consolidates per-feature core and runners+widget chunks without shell leaks", () => {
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
        `${ui}/windows/side-dock/SideDockWindow.tsx`,
        `${ui}/windows/settings/SettingsWindow.tsx`,
        `${ui}/features/todos/TodosGate.tsx`,
      ],
    }],
    [utilFile, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/TodosGate.tsx`, { importedIds: [`${ui}/features/todos/todoMigration.ts`], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/todoMigration.ts`, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${ui}/windows/island/IslandApp.tsx`, {
      importedIds: [
        islandFile,
        `${ui}/features/todos/plugin/island.tsx`,
        `${ui}/features/todos/plugin/runners.tsx`,
        `${ui}/features/todos/plugin/widget.tsx`,
      ],
      dynamicallyImportedIds: [],
    }],
    [islandFile, { importedIds: [`${lucide}/lucide-react.mjs`], dynamicallyImportedIds: [] }],
    [`${ui}/windows/desktop-widgets/DesktopWidgetsApp.tsx`, {
      importedIds: [],
      dynamicallyImportedIds: [
        `${ui}/features/todos/plugin/runners.tsx`,
        `${ui}/features/todos/plugin/widget.tsx`,
      ],
    }],
    [`${ui}/windows/side-dock/SideDockWindow.tsx`, {
      importedIds: [],
      dynamicallyImportedIds: [
        `${ui}/features/todos/plugin/island.tsx`,
        `${ui}/features/todos/plugin/runners.tsx`,
      ],
    }],
    [`${ui}/windows/settings/SettingsWindow.tsx`, {
      importedIds: [settingsFile],
      dynamicallyImportedIds: [`${ui}/features/todos/plugin/settings.tsx`],
    }],
    [settingsFile, { importedIds: [`${lucide}/lucide-react.mjs`], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/plugin/island.tsx`, {
      importedIds: [`${ui}/features/todos/plugin/islandState.ts`, `${ui}/features/todos/plugin/todoLines.ts`, `${ui}/features/todos/TodoPanel.tsx`],
      dynamicallyImportedIds: [],
    }],
    [`${ui}/features/todos/TodoPanel.tsx`, { importedIds: [`${ui}/features/todos/storage.ts`], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/plugin/runners.tsx`, {
      importedIds: [`${ui}/features/todos/plugin/islandState.ts`, `${ui}/features/todos/plugin/todoLines.ts`, `${ui}/features/todos/storage.ts`, `${ui}/features/todos/api.ts`],
      dynamicallyImportedIds: [],
    }],
    [`${ui}/features/todos/plugin/widget.tsx`, {
      importedIds: [`${ui}/features/todos/plugin/islandState.ts`, `${ui}/features/todos/TodoCard.tsx`],
      dynamicallyImportedIds: [],
    }],
    [`${ui}/features/todos/TodoCard.tsx`, { importedIds: [`${ui}/features/todos/storage.ts`], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/plugin/settings.tsx`, { importedIds: [`${ui}/features/todos/storage.ts`, `${ui}/features/todos/api.ts`], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/plugin/islandState.ts`, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/plugin/todoLines.ts`, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/storage.ts`, { importedIds: [], dynamicallyImportedIds: [] }],
    [`${ui}/features/todos/api.ts`, { importedIds: [], dynamicallyImportedIds: [] }],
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
  assert.equal(chunkOf(`${lucide}/lucide-react.mjs`, meta), "lucide-unused");
  assert.equal(chunkOf(`${lucide}/icons/__unused_icon__.mjs`, meta), "lucide-unused");
  assert.equal(chunkOf(`${lucide}/icons/${islandIcon}`, meta), islandIcon === settingsIcon ? "lucide-app-icons" : "lucide-island-icons");
  if (settingsIcon !== islandIcon) {
    assert.equal(chunkOf(`${lucide}/icons/${settingsIcon}`, meta), "lucide-settings-icons");
  }
  assert.equal(chunkOf(utilFile, meta), "utils-core");
  assert.equal(chunkOf(`${ui}/features/todos/TodosGate.tsx`, meta), undefined);
  assert.equal(chunkOf(`${ui}/features/todos/todoMigration.ts`, meta), undefined);
  assert.equal(chunkOf(`${ui}/features/todos/plugin/island.tsx`, meta), undefined);
  assert.equal(chunkOf(`${ui}/features/todos/TodoPanel.tsx`, meta), undefined);
  assert.equal(chunkOf(`${ui}/features/todos/plugin/settings.tsx`, meta), undefined);
  assert.equal(chunkOf(`${ui}/features/todos/plugin/islandState.ts`, meta), "feat-todos-core");
  assert.equal(chunkOf(`${ui}/features/todos/plugin/todoLines.ts`, meta), "feat-todos-core");
  assert.equal(chunkOf(`${ui}/features/todos/storage.ts`, meta), "feat-todos-shared");
  assert.equal(chunkOf(`${ui}/features/todos/api.ts`, meta), "feat-todos-shared");
  assert.equal(chunkOf(`${ui}/features/todos/plugin/runners.tsx`, meta), "feat-todos-rw");
  assert.equal(chunkOf(`${ui}/features/todos/plugin/widget.tsx`, meta), "feat-todos-rw");
  assert.equal(chunkOf(`${ui}/features/todos/TodoCard.tsx`, meta), "feat-todos-rw");
});
