import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import ts from "typescript";
import { ownerMapFromCatalog } from "../../../src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts";
import {
  DESKTOP_WIDGET_RUNNERS,
  ISLAND_MODULE_OWNERS_BY_ROOT,
  LINE_MODULE_OWNERS_BY_ROOT,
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

const FEATURES_DIR = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const catalog = JSON.parse(readFileSync(join(FEATURES_DIR, "builtins.json"), "utf8"));
const ownerByRoot = ownerMapFromCatalog(catalog.plugins);

const EXTENSIONS = ["", ".ts", ".tsx", ".mts", ".mjs", "/index.ts", "/index.tsx"];

function resolveLocalFile(fromFile, specifier) {
  if (!specifier.startsWith(".")) return null;
  const base = resolve(dirname(fromFile), specifier);
  for (const ext of EXTENSIONS) {
    const candidate = base + ext;
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  return null;
}

const sourceCache = new Map();

function parseSource(filePath) {
  let cached = sourceCache.get(filePath);
  if (!cached) {
    const text = readFileSync(filePath, "utf8");
    cached = ts.createSourceFile(filePath, text, ts.ScriptTarget.Latest, true, filePath.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
    sourceCache.set(filePath, cached);
  }
  return cached;
}

const valuesCache = new Map();

function exportedValues(filePath, stack = new Set()) {
  const cached = valuesCache.get(filePath);
  if (cached) return cached;
  if (stack.has(filePath)) return { strings: new Map(), objectOwners: new Map() };
  stack.add(filePath);
  const sf = parseSource(filePath);
  const strings = new Map();
  const objectOwners = new Map();
  for (const stmt of sf.statements) {
    if (ts.isImportDeclaration(stmt) && ts.isStringLiteral(stmt.moduleSpecifier) && stmt.importClause?.namedBindings && ts.isNamedImports(stmt.importClause.namedBindings)) {
      const target = resolveLocalFile(filePath, stmt.moduleSpecifier.text);
      if (!target) continue;
      const imported = exportedValues(target, stack);
      for (const el of stmt.importClause.namedBindings.elements) {
        const name = (el.propertyName ?? el.name).text;
        const local = el.name.text;
        if (imported.strings.has(name)) strings.set(local, imported.strings.get(name));
        if (imported.objectOwners.has(name)) objectOwners.set(local, imported.objectOwners.get(name));
      }
    }
  }
  for (const stmt of sf.statements) {
    if (!ts.isVariableStatement(stmt)) continue;
    for (const decl of stmt.declarationList.declarations) {
      if (!ts.isIdentifier(decl.name) || !decl.initializer) continue;
      const init = unwrapExpr(decl.initializer);
      if (ts.isStringLiteral(init) || ts.isNoSubstitutionTemplateLiteral(init)) {
        strings.set(decl.name.text, init.text);
      } else if (ts.isObjectLiteralExpression(init)) {
        const ownerProp = getObjectProp(init, "owner");
        if (ownerProp) {
          const ownerExpr = unwrapExpr(ownerProp);
          if (ts.isIdentifier(ownerExpr) && ownerExpr.text === "BUILTIN") objectOwners.set(decl.name.text, null);
          else {
            const val = resolveString(ownerExpr, strings);
            if (val !== null) objectOwners.set(decl.name.text, val);
          }
        }
      }
    }
  }
  stack.delete(filePath);
  const out = { strings, objectOwners };
  valuesCache.set(filePath, out);
  return out;
}

function unwrapExpr(node) {
  let cur = node;
  while (cur && (ts.isAsExpression(cur) || ts.isSatisfiesExpression(cur) || ts.isParenthesizedExpression(cur))) {
    cur = cur.expression;
  }
  return cur;
}

function buildFileEnv(filePath) {
  const sf = parseSource(filePath);
  const { strings, objectOwners } = exportedValues(filePath);
  const slotVars = new Map();
  for (const stmt of sf.statements) {
    if (ts.isVariableStatement(stmt)) {
      for (const decl of stmt.declarationList.declarations) {
        if (!ts.isIdentifier(decl.name) || !decl.initializer || !ts.isCallExpression(decl.initializer)) continue;
        const callee = decl.initializer.expression;
        if (ts.isIdentifier(callee) && callee.text === "defineSlot" && decl.initializer.arguments[0]) {
          const slotName = resolveString(decl.initializer.arguments[0], strings);
          if (slotName) slotVars.set(decl.name.text, slotName);
        } else if (ts.isIdentifier(callee) && callee.text === "settingsSections") {
          slotVars.set(decl.name.text, "settings.section/v1");
        }
      }
    }
  }
  return { sf, strings, objectOwners, slotVars };
}

function resolveString(node, strings) {
  if (!node) return null;
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (ts.isIdentifier(node)) return strings.get(node.text) ?? null;
  if (ts.isAsExpression(node) || ts.isSatisfiesExpression(node) || ts.isParenthesizedExpression(node)) {
    return resolveString(node.expression, strings);
  }
  return null;
}

function resolveNumber(node) {
  if (!node) return null;
  if (ts.isNumericLiteral(node)) return Number(node.text);
  if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(node.operand)) {
    return -Number(node.operand.text);
  }
  return null;
}

function resolveOwnerArg(node, strings, objectOwners = new Map()) {
  if (!node) return null;
  const expr = unwrapExpr(node);
  if (ts.isIdentifier(expr) && expr.text === "BUILTIN") return null;
  if (ts.isPropertyAccessExpression(expr) && expr.name.text === "owner" && ts.isIdentifier(expr.expression) && objectOwners.has(expr.expression.text)) {
    return objectOwners.get(expr.expression.text);
  }
  const resolved = resolveString(expr, strings);
  assert.notEqual(resolved, null, `could not statically resolve owner expression: ${node.getText()}`);
  return resolved;
}

function getObjectProp(obj, name) {
  if (!ts.isObjectLiteralExpression(obj)) return null;
  for (const prop of obj.properties) {
    if (ts.isPropertyAssignment(prop) && ts.isIdentifier(prop.name) && prop.name.text === name) return prop.initializer;
  }
  return null;
}

function walk(node, visit) {
  visit(node);
  ts.forEachChild(node, (child) => walk(child, visit));
}

function featureRoots() {
  return readdirSync(FEATURES_DIR, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
}

function resolveSlotTarget(expr, slotVars, strings) {
  if (ts.isIdentifier(expr)) return slotVars.get(expr.text) ?? expr.text;
  if (ts.isCallExpression(expr) && ts.isIdentifier(expr.expression)) {
    if (expr.expression.text === "defineSlot" && expr.arguments[0]) {
      return resolveString(expr.arguments[0], strings) ?? expr.expression.text;
    }
    if (expr.expression.text === "settingsSections") return "settings.section/v1";
  }
  return null;
}

test("RUNNER_REGS_BY_ROOT matches every features/*/plugin/runners.tsx registration id and owner", () => {
  const actual = {};
  for (const root of featureRoots()) {
    const file = join(FEATURES_DIR, root, "plugin", "runners.tsx");
    if (!existsSync(file)) continue;
    const { sf, strings, slotVars } = buildFileEnv(file);
    const regs = [];
    walk(sf, (node) => {
      if (!ts.isCallExpression(node) || !ts.isPropertyAccessExpression(node.expression)) return;
      if (node.expression.name.text !== "add") return;
      const target = resolveSlotTarget(node.expression.expression, slotVars, strings);
      if (target !== "island.runner/v1") return;
      const item = node.arguments[0];
      const id = resolveString(getObjectProp(item, "id"), strings);
      assert.ok(id, `missing runner id in ${root}/plugin/runners.tsx`);
      const owner = resolveOwnerArg(node.arguments[1], strings);
      regs.push({ id, owner });
    });
    actual[root] = regs;
  }

  assert.deepEqual(Object.keys(RUNNER_REGS_BY_ROOT).sort(), Object.keys(actual).sort());
  for (const root of Object.keys(actual)) {
    assert.deepEqual(RUNNER_REGS_BY_ROOT[root], actual[root], `runner manifest mismatch for ${root}`);
  }
});

function widgetMetaOwners(root) {
  const file = join(FEATURES_DIR, root, "plugin", "widgets.ts");
  if (!existsSync(file)) return [];
  const { sf, strings, objectOwners } = buildFileEnv(file);
  const owners = new Set();
  walk(sf, (node) => {
    if (!ts.isPropertyAssignment(node) || !ts.isIdentifier(node.name) || node.name.text !== "owner") return;
    owners.add(resolveOwnerArg(node.initializer, strings, objectOwners));
  });
  return [...owners];
}

test("every plugin/{island,line,side,overlay,widget}.tsx owner is covered by its loader owners", () => {
  const kinds = [
    { file: "island.tsx", overrides: ISLAND_MODULE_OWNERS_BY_ROOT },
    { file: "line.tsx", overrides: LINE_MODULE_OWNERS_BY_ROOT },
    { file: "side.tsx", overrides: new Map() },
    { file: "overlay.tsx", overrides: new Map() },
    { file: "widget.tsx", overrides: new Map() },
  ];
  const slotTargets = new Set([
    "island.page/v1",
    "island.header/v1",
    "island.collapsed/v1",
    "island.collapsed-center/v1",
    "island.alert/v1",
    "island.notice/v1",
    "island.line/v1",
    "island.side/v1",
    "island.overlay/v1",
    "island.widget/v1",
    "side-dock.action/v1",
    "pageSlot",
    "widgetSlot",
    "noticeSlot",
    "overlaySlot",
    "sideSlot",
    "lineSlot",
    "headerSlot",
    "alertSlot",
    "collapsedSlot",
    "gaugeSlot",
    "barSlot",
    "centerSlot",
    "summarySlot",
    "dockSlot",
  ]);
  for (const { file: fileName, overrides } of kinds) {
    for (const root of featureRoots()) {
      const file = join(FEATURES_DIR, root, "plugin", fileName);
      if (!existsSync(file)) continue;
      const { sf, strings, objectOwners, slotVars } = buildFileEnv(file);
      const declaredOwners = overrides.get(root) ?? [ownerByRoot.get(root) ?? null];
      const actualOwners = new Set();
      walk(sf, (node) => {
        if (!ts.isCallExpression(node) || !ts.isPropertyAccessExpression(node.expression)) return;
        if (node.expression.name.text !== "add") return;
        const target = resolveSlotTarget(node.expression.expression, slotVars, strings);
        if (!target || !slotTargets.has(target)) return;
        const ownerArg = node.arguments[1];
        if (
          fileName === "widget.tsx" &&
          ownerArg &&
          ts.isPropertyAccessExpression(ownerArg) &&
          ownerArg.name.text === "owner" &&
          ts.isIdentifier(ownerArg.expression) &&
          !objectOwners.has(ownerArg.expression.text)
        ) {
          const metaOwners = widgetMetaOwners(root);
          assert.ok(metaOwners.length > 0, `could not resolve widget meta owners for ${root}`);
          for (const owner of metaOwners) actualOwners.add(owner);
          return;
        }
        actualOwners.add(resolveOwnerArg(ownerArg, strings, objectOwners));
      });
      for (const owner of actualOwners) {
        assert.ok(
          declaredOwners.includes(owner),
          `${root}/plugin/${fileName} registers owner=${String(owner)} which is not covered by loader owners ${JSON.stringify(declaredOwners)}`,
        );
      }
    }
  }
});

test("settingsManifest matches every features/*/plugin/settings.tsx registration and PAGE_ONLY_SETTINGS_ROOTS", () => {
  const actualCategories = [];
  const actualSections = [];
  const actualStyles = [];
  const actualRunners = [];
  const actualPageOnly = [];
  const ownersMap = settingsOwnersByRoot();

  for (const root of featureRoots()) {
    const file = join(FEATURES_DIR, root, "plugin", "settings.tsx");
    if (!existsSync(file)) continue;
    const { sf, strings, slotVars } = buildFileEnv(file);
    let hasCategory = false;
    let hasSharedSlot = false;
    const fileOwners = new Set();

    walk(sf, (node) => {
      if (!ts.isCallExpression(node)) return;
      if (ts.isIdentifier(node.expression) && node.expression.text === "addSettingsCategory") {
        hasCategory = true;
        const id = resolveString(node.arguments[0], strings);
        const owner = resolveOwnerArg(node.arguments[2], strings);
        assert.ok(id, `missing category id in ${root}/plugin/settings.tsx`);
        actualCategories.push({ id, root, owner });
        fileOwners.add(owner);
        return;
      }
      if (!ts.isPropertyAccessExpression(node.expression) || node.expression.name.text !== "add") return;
      const target = resolveSlotTarget(node.expression.expression, slotVars, strings);
      if (target === "settings.section/v1") {
        hasSharedSlot = true;
        const item = node.arguments[0];
        const id = resolveString(getObjectProp(item, "id"), strings);
        const category = resolveString(getObjectProp(item, "category"), strings);
        const order = resolveNumber(getObjectProp(item, "order"));
        const owner = resolveOwnerArg(node.arguments[1], strings);
        assert.ok(id && category && order !== null, `incomplete settingsSections entry in ${root}/plugin/settings.tsx`);
        actualSections.push({ id, category, order, root, owner });
        fileOwners.add(owner);
      } else if (target === "islandItemStyles") {
        hasSharedSlot = true;
        const item = node.arguments[0];
        const idExpr = getObjectProp(item, "id");
        assert.ok(idExpr && ts.isCallExpression(idExpr) && ts.isIdentifier(idExpr.expression) && idExpr.expression.text === "islandItemStyleId");
        const styleItem = resolveString(idExpr.arguments[0], strings);
        const order = resolveNumber(getObjectProp(item, "order"));
        const owner = resolveOwnerArg(node.arguments[1], strings);
        assert.ok(styleItem && order !== null, `incomplete islandItemStyles entry in ${root}/plugin/settings.tsx`);
        actualStyles.push({ item: styleItem, order, root, owner });
        fileOwners.add(owner);
      } else if (target === "settingsRunners") {
        hasSharedSlot = true;
        const item = node.arguments[0];
        const id = resolveString(getObjectProp(item, "id"), strings);
        const owner = resolveOwnerArg(node.arguments[1], strings);
        assert.ok(id, `missing settingsRunners id in ${root}/plugin/settings.tsx`);
        actualRunners.push({ id, root, owner });
        fileOwners.add(owner);
      } else if (target === "shortcutSections" || target === "shortcutReferences" || target === "noticeSources") {
        hasSharedSlot = true;
        fileOwners.add(resolveOwnerArg(node.arguments[1], strings));
      }
    });

    if (hasCategory && !hasSharedSlot) actualPageOnly.push(root);
    const declaredOwners = ownersMap.get(root) ?? [ownerByRoot.get(root) ?? null];
    for (const owner of fileOwners) {
      assert.ok(
        declaredOwners.includes(owner),
        `${root}/plugin/settings.tsx registers owner=${String(owner)} not covered by settingsOwnersByRoot`,
      );
    }
  }

  assert.deepEqual(SETTINGS_CATEGORY_REGISTRATIONS, actualCategories);
  assert.deepEqual(SETTINGS_SECTION_REGISTRATIONS, actualSections);
  assert.deepEqual(SETTINGS_STYLE_REGISTRATIONS, actualStyles);
  assert.deepEqual(SETTINGS_RUNNER_REGISTRATIONS, actualRunners);
  assert.deepEqual([...PAGE_ONLY_SETTINGS_ROOTS].sort(), actualPageOnly.sort());
});

test("window runner maps reference only existing runner ids and runnerOwnersByRoot includes builtin status-light", () => {
  for (const [widgetId, runners] of Object.entries(DESKTOP_WIDGET_RUNNERS)) {
    for (const runnerId of runners) {
      assert.ok(RUNNER_ROOT_BY_ID.has(runnerId), `desktop widget ${widgetId} references unknown runner ${runnerId}`);
    }
  }
  for (const [pageId, runners] of Object.entries(SIDE_DOCK_PAGE_RUNNERS)) {
    for (const runnerId of runners) {
      assert.ok(RUNNER_ROOT_BY_ID.has(runnerId), `side dock page ${pageId} references unknown runner ${runnerId}`);
    }
  }
  assert.deepEqual(runnerOwnersByRoot().get("center-pattern"), ["center-pattern", null]);
  assert.deepEqual(runnerOwnersByRoot().get("plugin-kernel"), [null, "messages"]);
});
