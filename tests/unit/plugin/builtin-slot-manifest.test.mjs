import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { ownerMapFromCatalog } from "../../../src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts";
import {
  DESKTOP_WIDGET_RUNNERS,
  RUNNER_REGS_BY_ROOT,
  RUNNER_ROOT_BY_ID,
  SIDE_DOCK_PAGE_RUNNERS,
  runnerOwnersByRoot,
} from "../../../src/desktop/ui/windows/island/slots/runnerManifest.ts";
import {
  PAGE_ONLY_SETTINGS_ROOTS,
  SETTINGS_CATEGORY_REGISTRATIONS,
  SETTINGS_RUNNER_REGISTRATIONS,
  SETTINGS_SECTION_REGISTRATIONS,
  SETTINGS_STYLE_REGISTRATIONS,
  settingsOwnersByRoot,
} from "../../../src/desktop/ui/windows/settings/slots/settingsManifest.ts";
import { analyzeModule, extractSlotRegistrations } from "./builtinSlotAst.mjs";

const FEATURES_DIR = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const WINDOWS_DIR = fileURLToPath(new URL("../../../src/desktop/ui/windows/", import.meta.url));
const catalog = JSON.parse(readFileSync(join(FEATURES_DIR, "builtins.json"), "utf8"));
const ownerByRoot = ownerMapFromCatalog(catalog.plugins);

function featureRoots() {
  return readdirSync(FEATURES_DIR, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
}

function parseBraceGlobRoots(filePath) {
  const text = readFileSync(filePath, "utf8");
  const match = /import\.meta\.glob\(\s*"\.\.\/\.\.\/\.\.\/features\/\{([^}]+)\}\/plugin\//.exec(text);
  assert.ok(match, `expected brace-scoped features glob in ${filePath}`);
  return match[1].split(",").map((part) => part.trim()).sort();
}

test("AST extractor tracks imported slot handles and fails on unknown slots, unknown add targets, or hidden wrappers", () => {
  const virtualFile = join(FEATURES_DIR, "todos", "plugin", "__virtual_test__.tsx");
  const importedHandleRegs = extractSlotRegistrations(virtualFile, {
    overrideText: `
      import { pageSlot } from "../../../windows/island/slots/pageSlot";
      pageSlot.add({ id: "demo", order: 10, component: () => null }, "todos");
    `,
  });
  assert.deepEqual(
    importedHandleRegs.map(({ slot, id, order, owner }) => ({ slot, id, order, owner })),
    [{ slot: "island.page/v1", id: "demo", order: 10, owner: "todos" }],
  );

  assert.throws(
    () =>
      extractSlotRegistrations(virtualFile, {
        overrideText: `
          import { defineSlot } from "../../plugin-kernel/slots";
          const x = defineSlot("island.brand-new/v1");
          x.add({ id: "a", component: () => null }, "todos");
        `,
      }),
    /unknown or dynamic defineSlot/,
  );

  assert.throws(
    () =>
      extractSlotRegistrations(virtualFile, {
        overrideText: `
          mysteryHandle.add({ id: "a", component: () => null }, "todos");
        `,
      }),
    /unrecognized \.add\(\) target/,
  );

  assert.throws(
    () =>
      extractSlotRegistrations(virtualFile, {
        overrideText: `
          import { registerViaHelper } from "./runners";
          registerViaHelper();
        `,
      }),
    /unrecognized top-level helper call/,
  );

  assert.throws(
    () =>
      extractSlotRegistrations(virtualFile, {
        overrideText: `
          import { defineSlot } from "../../plugin-kernel/slots";
          const slot = defineSlot("island.runner/v1");
          function wrap(target) { return target; }
          wrap(slot);
        `,
      }),
    /slot handle "slot" passed to helper/,
  );

  assert.throws(
    () =>
      extractSlotRegistrations(virtualFile, {
        overrideText: `
          export const nothingRegistered = true;
        `,
      }),
    /produced 0 recognized slot registrations/,
  );
});

test("RUNNER_REGS_BY_ROOT and runnerBuiltins glob cover only lazy window runner roots and match runners.tsx", () => {
  const neededRunnerIds = new Set([
    ...Object.values(DESKTOP_WIDGET_RUNNERS).flat(),
    ...Object.values(SIDE_DOCK_PAGE_RUNNERS).flat(),
  ]);
  const expectedRoots = new Set();
  for (const root of featureRoots()) {
    const file = join(FEATURES_DIR, root, "plugin", "runners.tsx");
    if (!existsSync(file)) continue;
    const regs = extractSlotRegistrations(file);
    if (regs.some((reg) => neededRunnerIds.has(reg.id))) expectedRoots.add(root);
  }

  const manifestRoots = Object.keys(RUNNER_REGS_BY_ROOT).sort();
  assert.deepEqual(manifestRoots, [...expectedRoots].sort());
  assert.deepEqual(parseBraceGlobRoots(join(WINDOWS_DIR, "island", "slots", "runnerBuiltins.ts")), manifestRoots);

  for (const root of manifestRoots) {
    const file = join(FEATURES_DIR, root, "plugin", "runners.tsx");
    const regs = extractSlotRegistrations(file);
    for (const reg of regs) {
      assert.equal(reg.slot, "island.runner/v1", `${root}/plugin/runners.tsx registered unexpected slot ${reg.slot}`);
    }
    assert.deepEqual(
      RUNNER_REGS_BY_ROOT[root],
      regs.map(({ id, owner }) => ({ id, owner })),
      `runner manifest mismatch for ${root}`,
    );
  }
});

test("pageBuiltins glob and owners match every features/*/plugin/page.ts and its island.tsx page registration", () => {
  const pageRoots = [];
  for (const root of featureRoots()) {
    const pageMetaFile = join(FEATURES_DIR, root, "plugin", "page.ts");
    if (!existsSync(pageMetaFile)) continue;
    pageRoots.push(root);
    const islandFile = join(FEATURES_DIR, root, "plugin", "island.tsx");
    assert.ok(existsSync(islandFile), `${root}/plugin/page.ts exists without island.tsx`);
    const regs = extractSlotRegistrations(islandFile, { allowDynamicIds: true });
    const pageRegs = regs.filter((reg) => reg.slot === "island.page/v1");
    assert.ok(pageRegs.length > 0, `${root}/plugin/island.tsx did not register island.page/v1`);
    const expectedOwner = ownerByRoot.get(root) ?? null;
    for (const reg of pageRegs) {
      assert.equal(reg.owner, expectedOwner, `${root}/plugin/island.tsx page owner mismatch`);
    }
  }
  assert.deepEqual(parseBraceGlobRoots(join(WINDOWS_DIR, "island", "slots", "pageBuiltins.ts")), pageRoots);
});

test("widgets.ts ids and owners match every features/*/plugin/widget.tsx registration", () => {
  for (const root of featureRoots()) {
    const metaFile = join(FEATURES_DIR, root, "plugin", "widgets.ts");
    const implFile = join(FEATURES_DIR, root, "plugin", "widget.tsx");
    assert.equal(existsSync(metaFile), existsSync(implFile), `${root}/plugin must have both widgets.ts and widget.tsx`);
    if (!existsSync(metaFile)) continue;

    const metaEnv = analyzeModule(metaFile);
    const declared = metaEnv.widgetArrays.get("islandWidgets");
    assert.ok(declared && declared.length > 0, `could not resolve islandWidgets in ${root}/plugin/widgets.ts`);

    const implRegs = extractSlotRegistrations(implFile);
    for (const reg of implRegs) {
      assert.equal(reg.slot, "island.widget/v1", `${root}/plugin/widget.tsx registered unexpected slot ${reg.slot}`);
    }
    assert.deepEqual(
      implRegs.map(({ id, owner }) => ({ id, owner })),
      declared.map(({ id, owner }) => ({ id, owner })),
      `widgets.ts vs widget.tsx mismatch for ${root}`,
    );
  }
});

test("settingsManifest matches every features/*/plugin/settings.tsx registration, PAGE_ONLY_SETTINGS_ROOTS, and has no un-placeholdered order ties", () => {
  const actualCategories = [];
  const actualSections = [];
  const actualStyles = [];
  const actualRunners = [];
  const actualPageOnly = [];
  const ownersMap = settingsOwnersByRoot();
  const settingsSharedByGroupOrder = new Map();

  for (const root of featureRoots()) {
    const file = join(FEATURES_DIR, root, "plugin", "settings.tsx");
    if (!existsSync(file)) continue;
    const regs = extractSlotRegistrations(file);
    let hasCategory = false;
    let hasSharedSlot = false;
    const fileOwners = new Set();

    for (const reg of regs) {
      fileOwners.add(reg.owner);
      if (reg.kind === "settingsCategory") {
        hasCategory = true;
        actualCategories.push({ id: reg.id, root, owner: reg.owner });
      } else if (reg.slot === "settings.runner/v1") {
        hasSharedSlot = true;
        actualRunners.push({ id: reg.id, root, owner: reg.owner });
      } else if (reg.exportName === "islandItemStyles") {
        hasSharedSlot = true;
        assert.ok(reg.styleItem && reg.order !== null, `incomplete islandItemStyles entry in ${root}/plugin/settings.tsx`);
        actualStyles.push({ item: reg.styleItem, order: reg.order, root, owner: reg.owner });
      } else if (reg.exportName === "shortcutSections" || reg.exportName === "shortcutReferences" || reg.exportName === "noticeSources") {
        hasSharedSlot = true;
        const key = `${reg.exportName}\0${reg.category}\0${reg.order}`;
        const list = settingsSharedByGroupOrder.get(key) ?? [];
        list.push(`${root}:${reg.id}`);
        settingsSharedByGroupOrder.set(key, list);
      } else if (reg.slot === "settings.section/v1") {
        hasSharedSlot = true;
        assert.ok(reg.id && reg.category && reg.order !== null, `incomplete settingsSections entry in ${root}/plugin/settings.tsx`);
        actualSections.push({ id: reg.id, category: reg.category, order: reg.order, root, owner: reg.owner });
      } else {
        assert.fail(`unexpected slot ${reg.slot} in ${root}/plugin/settings.tsx`);
      }
    }

    if (hasCategory && !hasSharedSlot) actualPageOnly.push(root);
    const declaredOwners = ownersMap.get(root) ?? [ownerByRoot.get(root) ?? null];
    for (const owner of fileOwners) {
      assert.ok(
        declaredOwners.includes(owner),
        `${root}/plugin/settings.tsx registers owner=${String(owner)} not covered by settingsOwnersByRoot`,
      );
    }
  }

  for (const { file, label } of [
    { file: join(WINDOWS_DIR, "settings", "ShortcutsSettingsPage.tsx"), label: "window:ShortcutsSettingsPage" },
    { file: join(WINDOWS_DIR, "settings", "notice-center", "NoticeCenterPage.tsx"), label: "window:NoticeCenterPage" },
  ]) {
    for (const reg of extractSlotRegistrations(file)) {
      if (!["shortcutSections", "shortcutReferences", "noticeSources"].includes(reg.exportName ?? "")) continue;
      const key = `${reg.exportName}\0${reg.category}\0${reg.order}`;
      const list = settingsSharedByGroupOrder.get(key) ?? [];
      list.push(`${label}:${reg.id}`);
      settingsSharedByGroupOrder.set(key, list);
    }
  }
  const settingsTies = [...settingsSharedByGroupOrder.entries()].filter(([, list]) => list.length > 1);
  assert.deepEqual(settingsTies, [], `unexpected un-placeholdered settings order ties: ${JSON.stringify(settingsTies)}`);

  assert.deepEqual(SETTINGS_CATEGORY_REGISTRATIONS, actualCategories);
  assert.deepEqual(SETTINGS_SECTION_REGISTRATIONS, actualSections);
  assert.deepEqual(SETTINGS_STYLE_REGISTRATIONS, actualStyles);
  assert.deepEqual(SETTINGS_RUNNER_REGISTRATIONS, actualRunners);
  assert.deepEqual([...PAGE_ONLY_SETTINGS_ROOTS].sort(), actualPageOnly.sort());
});

test("window runner maps reconcile against real widgets.ts ids, non-onDemand page.ts ids, and same-root runners.tsx", () => {
  const widgetRootById = new Map();
  const nonOnDemandPageRootById = new Map();

  for (const root of featureRoots()) {
    const widgetMetaFile = join(FEATURES_DIR, root, "plugin", "widgets.ts");
    if (existsSync(widgetMetaFile)) {
      const widgets = analyzeModule(widgetMetaFile).widgetArrays.get("islandWidgets") ?? [];
      for (const widget of widgets) widgetRootById.set(widget.id, root);
    }
    const pageMetaFile = join(FEATURES_DIR, root, "plugin", "page.ts");
    if (existsSync(pageMetaFile)) {
      const pageMeta = analyzeModule(pageMetaFile).objectMeta.get("islandPage");
      assert.ok(pageMeta?.id, `missing islandPage.id in ${root}/plugin/page.ts`);
      if (!pageMeta.onDemand && existsSync(join(FEATURES_DIR, root, "plugin", "runners.tsx"))) {
        nonOnDemandPageRootById.set(pageMeta.id, root);
      }
    }
  }

  for (const [widgetId, runners] of Object.entries(DESKTOP_WIDGET_RUNNERS)) {
    const widgetRoot = widgetRootById.get(widgetId);
    assert.ok(widgetRoot, `DESKTOP_WIDGET_RUNNERS references unknown widget id "${widgetId}"`);
    assert.ok(runners.length > 0, `DESKTOP_WIDGET_RUNNERS["${widgetId}"] must list at least one runner`);
    for (const runnerId of runners) {
      assert.equal(
        RUNNER_ROOT_BY_ID.get(runnerId),
        widgetRoot,
        `desktop widget ${widgetId} (root ${widgetRoot}) references runner ${runnerId} from ${RUNNER_ROOT_BY_ID.get(runnerId)}`,
      );
    }
  }

  assert.deepEqual(
    Object.keys(SIDE_DOCK_PAGE_RUNNERS).sort(),
    [...nonOnDemandPageRootById.keys()].sort(),
    "SIDE_DOCK_PAGE_RUNNERS keys must match every non-onDemand built-in page that has runners.tsx",
  );
  for (const [pageId, runners] of Object.entries(SIDE_DOCK_PAGE_RUNNERS)) {
    const pageRoot = nonOnDemandPageRootById.get(pageId);
    assert.ok(runners.length > 0, `SIDE_DOCK_PAGE_RUNNERS["${pageId}"] must list at least one runner`);
    for (const runnerId of runners) {
      assert.equal(
        RUNNER_ROOT_BY_ID.get(runnerId),
        pageRoot,
        `side dock page ${pageId} (root ${pageRoot}) references runner ${runnerId} from ${RUNNER_ROOT_BY_ID.get(runnerId)}`,
      );
    }
  }

  assert.deepEqual(runnerOwnersByRoot().get("todos"), ["todos"]);
  assert.deepEqual(runnerOwnersByRoot().get("media"), ["music"]);
});
