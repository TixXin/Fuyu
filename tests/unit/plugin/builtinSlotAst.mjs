import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import { dirname, resolve } from "node:path";
import ts from "typescript";
import { SLOTS } from "@fuyu/plugin-base/protocol";
import { HOVER_ONLY_ITEM_ID, USAGE_PROVIDERS, usageItemId } from "../../../src/desktop/ui/features/claude-usage/usageRing.ts";
import { COMPACT_USAGE_BAR_ITEM_ID } from "../../../src/desktop/ui/features/claude-usage/compactBar.ts";

const EXTENSIONS = ["", ".ts", ".tsx", ".mts", ".mjs", "/index.ts", "/index.tsx"];
const KNOWN_SLOTS = new Set(Object.keys(SLOTS));
const sourceCache = new Map();
const moduleCache = new Map();

export function resolveLocalFile(fromFile, specifier) {
  if (!specifier.startsWith(".")) return null;
  const base = resolve(dirname(fromFile), specifier);
  for (const ext of EXTENSIONS) {
    const candidate = base + ext;
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  return null;
}

export function parseSource(filePath, overrideText) {
  if (overrideText !== undefined) {
    return ts.createSourceFile(filePath, overrideText, ts.ScriptTarget.Latest, true, filePath.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  }
  let cached = sourceCache.get(filePath);
  if (!cached) {
    cached = ts.createSourceFile(filePath, readFileSync(filePath, "utf8"), ts.ScriptTarget.Latest, true, filePath.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
    sourceCache.set(filePath, cached);
  }
  return cached;
}

export function unwrapExpr(node) {
  let cur = node;
  while (cur && (ts.isAsExpression(cur) || ts.isSatisfiesExpression(cur) || ts.isParenthesizedExpression(cur))) cur = cur.expression;
  return cur;
}

export function getObjectProp(obj, name) {
  if (!obj || !ts.isObjectLiteralExpression(obj)) return null;
  for (const prop of obj.properties) {
    if (ts.isPropertyAssignment(prop) && ts.isIdentifier(prop.name) && prop.name.text === name) return prop.initializer;
    if (ts.isShorthandPropertyAssignment(prop) && prop.name.text === name) return prop.name;
  }
  return null;
}

export function resolveString(node, strings) {
  if (!node) return null;
  const expr = unwrapExpr(node);
  if (ts.isStringLiteral(expr) || ts.isNoSubstitutionTemplateLiteral(expr)) return expr.text;
  return ts.isIdentifier(expr) ? (strings.get(expr.text) ?? null) : null;
}

export function resolveNumber(node) {
  if (!node) return null;
  const expr = unwrapExpr(node);
  if (ts.isNumericLiteral(expr)) return Number(expr.text);
  if (ts.isPrefixUnaryExpression(expr) && expr.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(expr.operand)) {
    return -Number(expr.operand.text);
  }
  return null;
}

export function resolveOwnerArg(node, strings, objectMeta = new Map()) {
  if (!node) return null;
  const expr = unwrapExpr(node);
  if (ts.isIdentifier(expr) && expr.text === "BUILTIN") return null;
  if (ts.isPropertyAccessExpression(expr) && expr.name.text === "owner" && ts.isIdentifier(expr.expression)) {
    const meta = objectMeta.get(expr.expression.text);
    if (meta && "owner" in meta) return meta.owner;
  }
  const resolved = resolveString(expr, strings);
  assert.notEqual(resolved, null, `could not statically resolve owner expression: ${node.getText()}`);
  return resolved;
}

export function walk(node, visit) {
  visit(node);
  ts.forEachChild(node, (child) => walk(child, visit));
}

function readOwnerProp(node, strings) {
  const expr = unwrapExpr(node);
  if (ts.isIdentifier(expr) && expr.text === "BUILTIN") return null;
  return resolveString(expr, strings);
}

function resolveObjectFromExpr(expr, strings, factories) {
  const node = unwrapExpr(expr);
  if (ts.isObjectLiteralExpression(node)) {
    const meta = {};
    const idProp = getObjectProp(node, "id");
    const ownerProp = getObjectProp(node, "owner");
    const orderProp = getObjectProp(node, "order");
    const onDemandProp = getObjectProp(node, "onDemand");
    if (idProp) meta.id = resolveString(idProp, strings);
    if (ownerProp) {
      const val = readOwnerProp(ownerProp, strings);
      if (val !== null || (ts.isIdentifier(unwrapExpr(ownerProp)) && unwrapExpr(ownerProp).text === "BUILTIN")) meta.owner = val;
    }
    if (orderProp) meta.order = resolveNumber(orderProp);
    if (onDemandProp) meta.onDemand = unwrapExpr(onDemandProp).kind === ts.SyntaxKind.TrueKeyword;
    return meta;
  }
  if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && factories.has(node.expression.text)) {
    const { params, body } = factories.get(node.expression.text);
    const localStrings = new Map(strings);
    const localNums = new Map();
    for (let i = 0; i < params.length; i += 1) {
      if (!params[i] || !node.arguments[i]) continue;
      const strVal = resolveString(node.arguments[i], strings);
      if (strVal !== null) localStrings.set(params[i], strVal);
      const numVal = resolveNumber(node.arguments[i]);
      if (numVal !== null) localNums.set(params[i], numVal);
    }
    const meta = {};
    const idProp = getObjectProp(body, "id");
    const ownerProp = getObjectProp(body, "owner");
    const orderProp = getObjectProp(body, "order");
    if (idProp) meta.id = resolveString(idProp, localStrings);
    if (ownerProp) meta.owner = readOwnerProp(ownerProp, localStrings);
    if (orderProp) {
      const o = unwrapExpr(orderProp);
      meta.order = ts.isIdentifier(o) && localNums.has(o.text) ? localNums.get(o.text) : resolveNumber(o);
    }
    return meta;
  }
  return null;
}

function resolveUsageWidgetList(init, strings) {
  if (!ts.isCallExpression(init) || !ts.isPropertyAccessExpression(init.expression)) return null;
  if (!ts.isIdentifier(init.expression.expression) || init.expression.expression.text !== "USAGE_PROVIDERS" || init.expression.name.text !== "map") return null;
  const body = init.arguments[0] && ts.isArrowFunction(init.arguments[0]) ? unwrapExpr(init.arguments[0].body) : null;
  if (!body || !ts.isObjectLiteralExpression(body)) return null;
  const owner = resolveOwnerArg(getObjectProp(body, "owner"), strings);
  return USAGE_PROVIDERS.map((provider) => ({ id: usageItemId(provider), owner }));
}

export function analyzeModule(filePath, stack = new Set(), overrideText = undefined) {
  if (overrideText === undefined && moduleCache.has(filePath)) return moduleCache.get(filePath);
  if (stack.has(filePath)) {
    return { sf: parseSource(filePath, overrideText), strings: new Map(), objectMeta: new Map(), widgetArrays: new Map(), slotVars: new Map(), setVars: new Set(), localFnNames: new Set() };
  }
  stack.add(filePath);
  const sf = parseSource(filePath, overrideText);
  const strings = new Map();
  const objectMeta = new Map();
  const widgetArrays = new Map();
  const slotVars = new Map();
  const setVars = new Set();
  const factories = new Map();
  const localFnNames = new Set();

  for (const stmt of sf.statements) {
    if (!ts.isImportDeclaration(stmt) || !ts.isStringLiteral(stmt.moduleSpecifier)) continue;
    const target = resolveLocalFile(filePath, stmt.moduleSpecifier.text);
    if (!target || !stmt.importClause?.namedBindings || !ts.isNamedImports(stmt.importClause.namedBindings)) continue;
    const imported = analyzeModule(target, stack);
    for (const el of stmt.importClause.namedBindings.elements) {
      const name = (el.propertyName ?? el.name).text;
      const local = el.name.text;
      if (imported.strings.has(name)) strings.set(local, imported.strings.get(name));
      if (imported.objectMeta.has(name)) objectMeta.set(local, imported.objectMeta.get(name));
      if (imported.widgetArrays.has(name)) widgetArrays.set(local, imported.widgetArrays.get(name));
      if (imported.slotVars.has(name)) {
        const entry = imported.slotVars.get(name);
        slotVars.set(local, { slot: entry.slot, exportName: entry.exportName ?? name });
      }
    }
  }

  for (const stmt of sf.statements) {
    if (ts.isFunctionDeclaration(stmt) && stmt.name) localFnNames.add(stmt.name.text);
    if (!ts.isVariableStatement(stmt)) continue;
    for (const decl of stmt.declarationList.declarations) {
      if (!ts.isIdentifier(decl.name) || !decl.initializer) continue;
      const init = unwrapExpr(decl.initializer);
      const varName = decl.name.text;
      if (ts.isArrowFunction(init)) {
        localFnNames.add(varName);
        const body = unwrapExpr(init.body);
        if (ts.isObjectLiteralExpression(body)) {
          factories.set(varName, { params: init.parameters.map((p) => (ts.isIdentifier(p.name) ? p.name.text : null)), body });
        }
        continue;
      }
      if (ts.isStringLiteral(init) || ts.isNoSubstitutionTemplateLiteral(init)) {
        strings.set(varName, init.text);
      } else if (ts.isNewExpression(init) && ts.isIdentifier(init.expression) && init.expression.text === "Set") {
        setVars.add(varName);
      } else if (ts.isCallExpression(init) && ts.isIdentifier(init.expression)) {
        if (init.expression.text === "defineSlot") {
          const slotName = resolveString(init.arguments[0], strings);
          assert.ok(slotName && KNOWN_SLOTS.has(slotName), `unknown or dynamic defineSlot(${init.arguments[0]?.getText(sf) ?? ""}) in ${filePath}`);
          slotVars.set(varName, { slot: slotName, exportName: varName });
        } else if (init.expression.text === "settingsSections") {
          slotVars.set(varName, { slot: "settings.section/v1", exportName: varName });
        } else {
          const obj = resolveObjectFromExpr(init, strings, factories);
          if (obj && (obj.id !== undefined || obj.owner !== undefined || obj.order !== undefined)) objectMeta.set(varName, obj);
        }
      } else if (ts.isObjectLiteralExpression(init)) {
        const obj = resolveObjectFromExpr(init, strings, factories);
        if (obj) objectMeta.set(varName, obj);
      } else if (ts.isArrayLiteralExpression(init)) {
        const items = [];
        let allResolved = init.elements.length > 0;
        for (const el of init.elements) {
          const unwrapped = unwrapExpr(el);
          if (ts.isIdentifier(unwrapped) && objectMeta.has(unwrapped.text)) items.push(objectMeta.get(unwrapped.text));
          else if (ts.isArrayLiteralExpression(unwrapped) && unwrapped.elements[0] && ts.isIdentifier(unwrapExpr(unwrapped.elements[0])) && objectMeta.has(unwrapExpr(unwrapped.elements[0]).text)) {
            items.push(objectMeta.get(unwrapExpr(unwrapped.elements[0]).text));
          } else allResolved = false;
        }
        if (allResolved) widgetArrays.set(varName, items);
      } else {
        const usageList = resolveUsageWidgetList(init, strings);
        if (usageList) widgetArrays.set(varName, usageList);
      }
    }
  }

  walk(sf, (node) => {
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer) {
      const init = unwrapExpr(node.initializer);
      if (ts.isNewExpression(init) && ts.isIdentifier(init.expression) && init.expression.text === "Set") setVars.add(node.name.text);
    }
  });

  stack.delete(filePath);
  const out = { sf, strings, objectMeta, widgetArrays, slotVars, setVars, localFnNames };
  if (overrideText === undefined) moduleCache.set(filePath, out);
  return out;
}

function extractGaugeMapOrders(sf, strings) {
  const entries = [];
  for (const stmt of sf.statements) {
    if (!ts.isVariableStatement(stmt)) continue;
    for (const decl of stmt.declarationList.declarations) {
      if (!ts.isIdentifier(decl.name) || decl.name.text !== "GAUGE_ITEMS" || !decl.initializer) continue;
      const init = unwrapExpr(decl.initializer);
      if (!ts.isNewExpression(init) || !init.arguments?.[0] || !ts.isArrayLiteralExpression(init.arguments[0])) continue;
      for (const el of init.arguments[0].elements) {
        if (ts.isSpreadElement(el) && ts.isCallExpression(el.expression) && ts.isPropertyAccessExpression(el.expression.expression) && el.expression.expression.expression.getText(sf) === "USAGE_PROVIDERS") {
          const tuple = el.expression.arguments[0] && ts.isArrowFunction(el.expression.arguments[0]) ? unwrapExpr(el.expression.arguments[0].body) : null;
          const obj = tuple && ts.isArrayLiteralExpression(tuple) ? unwrapExpr(tuple.elements[1]) : null;
          const order = resolveNumber(getObjectProp(obj, "order")) ?? 0;
          for (const provider of USAGE_PROVIDERS) entries.push({ id: usageItemId(provider), order });
        } else if (ts.isArrayLiteralExpression(el) && el.elements.length >= 2) {
          const keyNode = unwrapExpr(el.elements[0]);
          const keyName = ts.isIdentifier(keyNode) ? keyNode.text : null;
          const id = keyName === "HOVER_ONLY_ITEM_ID" ? HOVER_ONLY_ITEM_ID : keyName === "COMPACT_USAGE_BAR_ITEM_ID" ? COMPACT_USAGE_BAR_ITEM_ID : resolveString(keyNode, strings);
          const order = resolveNumber(getObjectProp(unwrapExpr(el.elements[1]), "order")) ?? 0;
          assert.ok(id, `could not resolve GAUGE_ITEMS key ${keyNode.getText(sf)}`);
          entries.push({ id, order });
        }
      }
    }
  }
  return entries;
}

const ALLOWED_TOP_LEVEL_SUBSCRIBERS = new Set(["subscribeBuiltinPlugins", "subscribePicks"]);

export function extractSlotRegistrations(filePath, options = {}) {
  const { overrideText, requireNonEmpty = true, allowDynamicIds = false, allowTopLevelHelpers = false } = options;
  const { sf, strings, objectMeta, widgetArrays, slotVars, setVars, localFnNames } = analyzeModule(filePath, new Set(), overrideText);
  const registrations = [];

  if (!allowTopLevelHelpers) {
    for (const stmt of sf.statements) {
      if (!ts.isExpressionStatement(stmt) || !ts.isCallExpression(stmt.expression)) continue;
      const callee = stmt.expression.expression;
      if (ts.isIdentifier(callee)) {
        if (callee.text === "addSettingsCategory" || localFnNames.has(callee.text) || ALLOWED_TOP_LEVEL_SUBSCRIBERS.has(callee.text)) continue;
        assert.fail(`unrecognized top-level helper call ${callee.text}(...) in ${filePath}; register slots directly instead of wrapping behind an imported helper`);
      }
    }
  }

  walk(sf, (node) => {
    if (!ts.isCallExpression(node)) return;

    if (ts.isIdentifier(node.expression) && node.expression.text === "defineSlot") {
      const slotName = resolveString(node.arguments[0], strings);
      assert.ok(slotName && KNOWN_SLOTS.has(slotName), `unknown or dynamic defineSlot(${node.arguments[0]?.getText(sf) ?? ""}) in ${filePath}`);
      return;
    }

    if (ts.isIdentifier(node.expression) && node.expression.text === "windowSlots") {
      assert.fail(`unrecognized windowSlots(...) call in ${filePath}; use defineSlot(...) so manifest checks can verify it`);
    }

    if (!(ts.isIdentifier(node.expression) && node.expression.text === "useSlotEntries")) {
      for (const arg of node.arguments) {
        const unwrapped = unwrapExpr(arg);
        if (ts.isIdentifier(unwrapped) && slotVars.has(unwrapped.text)) {
          assert.fail(`slot handle "${unwrapped.text}" passed to helper ${node.expression.getText(sf)}(...) in ${filePath}; register directly on the slot handle`);
        }
      }
    }

    if (ts.isIdentifier(node.expression) && node.expression.text === "addSettingsCategory") {
      const id = resolveString(node.arguments[0], strings);
      const owner = resolveOwnerArg(node.arguments[2], strings, objectMeta);
      assert.ok(id, `missing category id in ${filePath}`);
      registrations.push({ kind: "settingsCategory", slot: "settings.category/v1", id, order: 0, owner });
      return;
    }

    if (!ts.isPropertyAccessExpression(node.expression) || node.expression.name.text !== "add") return;
    const receiver = unwrapExpr(node.expression.expression);
    if ((ts.isPropertyAccessExpression(receiver) && receiver.name.text === "classList") || (ts.isIdentifier(receiver) && setVars.has(receiver.text))) return;

    let slotInfo = null;
    if (ts.isIdentifier(receiver) && slotVars.has(receiver.text)) slotInfo = slotVars.get(receiver.text);
    else if (ts.isCallExpression(receiver) && ts.isIdentifier(receiver.expression)) {
      if (receiver.expression.text === "defineSlot") {
        const slotName = resolveString(receiver.arguments[0], strings);
        assert.ok(slotName && KNOWN_SLOTS.has(slotName), `unknown or dynamic defineSlot(${receiver.arguments[0]?.getText(sf) ?? ""}) in ${filePath}`);
        slotInfo = { slot: slotName, exportName: null };
      } else if (receiver.expression.text === "settingsSections") {
        slotInfo = { slot: "settings.section/v1", exportName: "settingsSections" };
      }
    }
    assert.ok(slotInfo !== null, `unrecognized .add() target "${receiver.getText(sf)}" in ${filePath}; slot registrations must use a resolvable slot handle`);

    const itemNode = unwrapExpr(node.arguments[0]);
    const ownerArg = node.arguments[1];

    if (ts.isIdentifier(itemNode) && itemNode.text === "item" && slotInfo.slot === "island.collapsed/v1") {
      const owner = resolveOwnerArg(ownerArg, strings, objectMeta);
      const gaugeEntries = extractGaugeMapOrders(sf, strings);
      assert.ok(gaugeEntries.length > 0, `could not extract GAUGE_ITEMS entries in ${filePath}`);
      for (const entry of gaugeEntries) registrations.push({ kind: "slot", slot: slotInfo.slot, exportName: slotInfo.exportName, id: entry.id, order: entry.order, owner });
      return;
    }

    if (ts.isObjectLiteralExpression(itemNode)) {
      const spread = itemNode.properties.find((prop) => ts.isSpreadAssignment(prop));
      if (spread) {
        const spreadExpr = unwrapExpr(spread.expression);
        if (ts.isIdentifier(spreadExpr) && objectMeta.has(spreadExpr.text)) {
          const meta = objectMeta.get(spreadExpr.text);
          const owner = ownerArg ? resolveOwnerArg(ownerArg, strings, objectMeta) : (meta.owner ?? null);
          assert.ok(meta.id, `missing spread id for ${spreadExpr.text} in ${filePath}`);
          registrations.push({ kind: "slot", slot: slotInfo.slot, exportName: slotInfo.exportName, id: meta.id, order: meta.order ?? 0, owner });
          return;
        }
        if (ts.isIdentifier(spreadExpr) && spreadExpr.text === "widget" && widgetArrays.has("COMPONENTS")) {
          for (const meta of widgetArrays.get("COMPONENTS")) registrations.push({ kind: "slot", slot: slotInfo.slot, exportName: slotInfo.exportName, id: meta.id, order: meta.order ?? 0, owner: meta.owner ?? null });
          return;
        }
        if (ts.isIdentifier(spreadExpr) && spreadExpr.text === "meta" && widgetArrays.has("islandWidgets")) {
          for (const meta of widgetArrays.get("islandWidgets")) registrations.push({ kind: "slot", slot: slotInfo.slot, exportName: slotInfo.exportName, id: meta.id, order: meta.order ?? 0, owner: meta.owner ?? null });
          return;
        }
        assert.fail(`unrecognized spread registration ${itemNode.getText(sf)} in ${filePath}`);
      }

      const idProp = getObjectProp(itemNode, "id");
      const orderProp = getObjectProp(itemNode, "order");
      const categoryProp = getObjectProp(itemNode, "category");
      const owner = resolveOwnerArg(ownerArg, strings, objectMeta);
      let styleItem = null;
      let id = resolveString(idProp, strings);
      if (!id && idProp && ts.isCallExpression(unwrapExpr(idProp))) {
        const call = unwrapExpr(idProp);
        if (ts.isIdentifier(call.expression) && call.expression.text === "islandItemStyleId") {
          styleItem = resolveString(call.arguments[0], strings);
          assert.ok(styleItem, `could not resolve islandItemStyleId(...) in ${filePath}`);
          id = `islandLayout.item.${styleItem}`;
        }
      }
      if (!id && allowDynamicIds && idProp && ts.isTemplateExpression(unwrapExpr(idProp))) id = idProp.getText(sf);
      assert.ok(id, `could not resolve registration id in ${filePath}: ${itemNode.getText(sf)}`);
      const category = categoryProp ? resolveString(categoryProp, strings) : null;
      const order = orderProp ? resolveNumber(orderProp) : 0;
      const dynamicOrder = orderProp !== null && order === null;
      if (dynamicOrder && !allowDynamicIds) assert.fail(`could not resolve numeric order in ${filePath}: ${orderProp.getText(sf)}`);
      registrations.push({ kind: "slot", slot: slotInfo.slot, exportName: slotInfo.exportName, id, order: dynamicOrder ? null : (order ?? 0), owner, category, styleItem });
      return;
    }

    assert.fail(`unrecognized slot registration argument ${itemNode?.getText(sf) ?? ""} in ${filePath}`);
  });

  if (requireNonEmpty) assert.ok(registrations.length > 0, `${filePath} produced 0 recognized slot registrations (possible unrecognized wrapper helper)`);
  return registrations;
}
