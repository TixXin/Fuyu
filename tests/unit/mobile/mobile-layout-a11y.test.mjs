import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import ts from "typescript";
import {
  FONT_SCALE_BADGE,
  FONT_SCALE_CAPSULE,
  FONT_SCALE_COMPACT_BODY,
  FONT_SCALE_CONTROL,
  FONT_SCALE_MOCK,
  FONT_SCALE_SINGLE_COL,
  FONT_SCALE_TITLE,
  isLargeFontScale,
} from "../../../src/mobile/src/ui/fontScale.ts";
import {
  CONTENT_MAX_WIDTH,
  MODAL_MAX_WIDTH,
  SESSION_MAX_WIDTH,
  SHEET_MAX_WIDTH,
  computeLayoutMetrics,
} from "../../../src/mobile/src/ui/layoutMetrics.ts";

const MIN_TOUCH_TARGET = 44;
const PRESSABLE_TAGS = new Set(["Pressable", "TouchableOpacity", "TouchableHighlight", "Clipboard.ClipboardPasteButton"]);

function listTsxFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    const stat = statSync(full);
    if (stat.isDirectory()) out.push(...listTsxFiles(full));
    else if (name.endsWith(".tsx")) out.push(full);
  }
  return out;
}

function numericLiteral(node) {
  if (ts.isNumericLiteral(node)) return Number(node.text);
  if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(node.operand)) {
    return -Number(node.operand.text);
  }
  return null;
}

function readObjectHeights(obj) {
  const out = { height: null, minHeight: null };
  for (const prop of obj.properties) {
    if (!ts.isPropertyAssignment(prop)) continue;
    const key = ts.isIdentifier(prop.name) || ts.isStringLiteral(prop.name) ? prop.name.text : null;
    if (key !== "height" && key !== "minHeight") continue;
    const value = numericLiteral(prop.initializer);
    if (value !== null) out[key] = value;
  }
  return out;
}

function collectStyleSheets(sourceFile) {
  const styles = new Map();
  const visit = (node) => {
    if (
      ts.isCallExpression(node) &&
      ts.isPropertyAccessExpression(node.expression) &&
      ts.isIdentifier(node.expression.expression) &&
      node.expression.expression.text === "StyleSheet" &&
      node.expression.name.text === "create" &&
      node.arguments.length === 1 &&
      ts.isObjectLiteralExpression(node.arguments[0])
    ) {
      for (const prop of node.arguments[0].properties) {
        if (!ts.isPropertyAssignment(prop) || !ts.isObjectLiteralExpression(prop.initializer)) continue;
        const key = ts.isIdentifier(prop.name) || ts.isStringLiteral(prop.name) ? prop.name.text : null;
        if (key) styles.set(key, readObjectHeights(prop.initializer));
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sourceFile);
  return styles;
}

function tagNameOf(node) {
  return node.tagName.getText();
}

function collectStyleRefsAndObjects(expr, out) {
  if (!expr) return;
  if (ts.isParenthesizedExpression(expr)) {
    collectStyleRefsAndObjects(expr.expression, out);
  } else if (ts.isArrowFunction(expr) || ts.isFunctionExpression(expr)) {
    if (ts.isBlock(expr.body)) {
      for (const stmt of expr.body.statements) {
        if (ts.isReturnStatement(stmt) && stmt.expression) collectStyleRefsAndObjects(stmt.expression, out);
      }
    } else {
      collectStyleRefsAndObjects(expr.body, out);
    }
  } else if (ts.isArrayLiteralExpression(expr)) {
    for (const element of expr.elements) collectStyleRefsAndObjects(element, out);
  } else if (ts.isConditionalExpression(expr)) {
    collectStyleRefsAndObjects(expr.whenTrue, out);
    collectStyleRefsAndObjects(expr.whenFalse, out);
  } else if (ts.isBinaryExpression(expr)) {
    collectStyleRefsAndObjects(expr.right, out);
  } else if (ts.isPropertyAccessExpression(expr) && ts.isIdentifier(expr.expression) && expr.expression.text === "styles") {
    out.refs.push(expr.name.text);
  } else if (ts.isObjectLiteralExpression(expr)) {
    out.objects.push(readObjectHeights(expr));
  }
}

test("font scale constants stay ordered and large-font threshold activates at AX sizes", () => {
  assert.ok(FONT_SCALE_MOCK > 1 && FONT_SCALE_MOCK < FONT_SCALE_BADGE);
  assert.ok(FONT_SCALE_BADGE < FONT_SCALE_CAPSULE);
  assert.ok(FONT_SCALE_CAPSULE < FONT_SCALE_TITLE);
  assert.ok(FONT_SCALE_TITLE < FONT_SCALE_CONTROL);
  assert.ok(FONT_SCALE_CONTROL < FONT_SCALE_COMPACT_BODY);
  assert.equal(isLargeFontScale(1), false);
  assert.equal(isLargeFontScale(1.3), false);
  assert.equal(isLargeFontScale(FONT_SCALE_SINGLE_COL), true);
  assert.equal(isLargeFontScale(2.35), true);
});

test("layout metrics adapt across iPhone SE, standard phone, AX5 large font, iPad portrait and split view", () => {
  const se = computeLayoutMetrics(375, 667, 1);
  assert.equal(se.narrow, true);
  assert.equal(se.tablet, false);
  assert.equal(se.singleColumn, false);
  assert.equal(se.horizontalPadding, 12);
  assert.equal(se.contentWidth, 375);

  const phoneAx5 = computeLayoutMetrics(393, 852, 2.35);
  assert.equal(phoneAx5.largeFont, true);
  assert.equal(phoneAx5.singleColumn, true);

  const splitNarrow = computeLayoutMetrics(320, 1024, 1);
  assert.equal(splitNarrow.narrow, true);
  assert.equal(splitNarrow.singleColumn, true);
  assert.ok(splitNarrow.modalWidth >= 280);

  const ipad = computeLayoutMetrics(768, 1024, 1);
  assert.equal(ipad.tablet, true);
  assert.equal(ipad.narrow, false);
  assert.equal(ipad.contentWidth, CONTENT_MAX_WIDTH);
  assert.equal(ipad.sessionWidth, SESSION_MAX_WIDTH);
  assert.equal(ipad.modalWidth, MODAL_MAX_WIDTH);
  assert.equal(ipad.sheetWidth, SHEET_MAX_WIDTH);
});

test("L-15: no pressable element declares a fixed height or minHeight under 44 pt", () => {
  const root = path.resolve("src/mobile");
  const files = [...listTsxFiles(path.join(root, "app")), ...listTsxFiles(path.join(root, "src/ui"))];
  const violations = [];

  for (const file of files) {
    const rel = path.relative(root, file).replace(/\\/g, "/");
    const content = readFileSync(file, "utf8");
    const sf = ts.createSourceFile(file, content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    const styles = collectStyleSheets(sf);

    const visit = (node) => {
      if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
        const tag = tagNameOf(node);
        if (PRESSABLE_TAGS.has(tag)) {
          const styleAttr = node.attributes.properties.find(
            (prop) => ts.isJsxAttribute(prop) && prop.name.text === "style",
          );
          if (styleAttr && ts.isJsxAttribute(styleAttr) && styleAttr.initializer && ts.isJsxExpression(styleAttr.initializer)) {
            const collected = { refs: [], objects: [] };
            collectStyleRefsAndObjects(styleAttr.initializer.expression, collected);
            const heights = [];
            const minHeights = [];
            for (const ref of collected.refs) {
              const info = styles.get(ref);
              if (!info) continue;
              if (info.height !== null) heights.push({ from: `styles.${ref}`, value: info.height });
              if (info.minHeight !== null) minHeights.push({ from: `styles.${ref}`, value: info.minHeight });
            }
            for (const obj of collected.objects) {
              if (obj.height !== null) heights.push({ from: "inline", value: obj.height });
              if (obj.minHeight !== null) minHeights.push({ from: "inline", value: obj.minHeight });
            }
            const line = sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1;
            for (const item of heights) {
              if (item.value < MIN_TOUCH_TARGET) {
                violations.push(`${rel}:${line} <${tag}> ${item.from} height=${item.value} (< ${MIN_TOUCH_TARGET})`);
              }
            }
            for (const item of minHeights) {
              if (item.value < MIN_TOUCH_TARGET) {
                violations.push(`${rel}:${line} <${tag}> ${item.from} minHeight=${item.value} (< ${MIN_TOUCH_TARGET})`);
              }
            }
          }
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
  }

  assert.deepEqual(violations, []);
});

test("L-36: every Modal follows reduced motion instead of hardcoding slide or fade", () => {
  const root = path.resolve("src/mobile");
  const files = [...listTsxFiles(path.join(root, "app")), ...listTsxFiles(path.join(root, "src/ui"))];
  const violations = [];
  let modalCount = 0;

  for (const file of files) {
    const rel = path.relative(root, file).replace(/\\/g, "/");
    const content = readFileSync(file, "utf8");
    const sf = ts.createSourceFile(file, content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);

    const visit = (node) => {
      if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
        if (tagNameOf(node) === "Modal") {
          modalCount += 1;
          const animAttr = node.attributes.properties.find(
            (prop) => ts.isJsxAttribute(prop) && prop.name.text === "animationType",
          );
          const line = sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1;
          if (!animAttr || !ts.isJsxAttribute(animAttr) || !animAttr.initializer) {
            violations.push(`${rel}:${line} <Modal> missing animationType`);
          } else if (ts.isStringLiteral(animAttr.initializer) && animAttr.initializer.text !== "none") {
            violations.push(`${rel}:${line} <Modal> hardcoded animationType="${animAttr.initializer.text}"`);
          }
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
  }

  assert.ok(modalCount >= 8, `expected at least 8 modals, found ${modalCount}`);
  assert.deepEqual(violations, []);
});
