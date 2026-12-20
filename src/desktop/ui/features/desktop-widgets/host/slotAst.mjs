import { readFileSync, statSync } from "node:fs";
import ts from "typescript";

const TARGET_SLOTS = new Set(["desktop.widget/v1", "island.widget/v1"]);
export const VALID_WIDGET_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
const MAX_CALL_DEPTH = 8;
const fileCache = new Map();

function propNameOf(nameNode, env) {
  if (!nameNode) return null;
  if (ts.isIdentifier(nameNode) || ts.isStringLiteralLike(nameNode) || ts.isNumericLiteral(nameNode)) {
    return nameNode.text;
  }
  if (ts.isComputedPropertyName(nameNode)) {
    const val = evalStaticValue(nameNode.expression, env);
    return typeof val === "string" ? val : null;
  }
  return null;
}

function evalStaticValue(node, env) {
  if (!node) return undefined;
  while (
    ts.isParenthesizedExpression(node) ||
    ts.isAsExpression(node) ||
    ts.isTypeAssertionExpression(node) ||
    ts.isSatisfiesExpression(node) ||
    ts.isNonNullExpression(node)
  ) {
    node = node.expression;
  }
  if (ts.isStringLiteralLike(node)) return node.text;
  if (ts.isNumericLiteral(node)) return Number(node.text);
  if (node.kind === ts.SyntaxKind.TrueKeyword) return true;
  if (node.kind === ts.SyntaxKind.FalseKeyword) return false;
  if (node.kind === ts.SyntaxKind.NullKeyword) return null;
  if (ts.isIdentifier(node)) {
    if (node.text === "undefined") return undefined;
    return env.has(node.text) ? env.get(node.text) : Symbol.for("unknown");
  }
  if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.ExclamationToken) {
    const inner = evalStaticValue(node.operand, env);
    if (typeof inner === "symbol") return inner;
    return !inner;
  }
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const left = evalStaticValue(node.left, env);
    const right = evalStaticValue(node.right, env);
    if (typeof left === "string" && (typeof right === "string" || typeof right === "number")) {
      return `${left}${right}`;
    }
    return Symbol.for("unknown");
  }
  if (ts.isTemplateExpression(node)) {
    let acc = node.head.text;
    for (const span of node.templateSpans) {
      const part = evalStaticValue(span.expression, env);
      if (typeof part !== "string" && typeof part !== "number") return Symbol.for("unknown");
      acc += `${part}${span.literal.text}`;
    }
    return acc;
  }
  if (ts.isObjectLiteralExpression(node)) {
    const obj = {};
    for (const prop of node.properties) {
      if (ts.isPropertyAssignment(prop)) {
        const key = propNameOf(prop.name, env);
        if (key !== null) obj[key] = evalStaticValue(prop.initializer, env);
      } else if (ts.isShorthandPropertyAssignment(prop)) {
        obj[prop.name.text] = env.has(prop.name.text) ? env.get(prop.name.text) : Symbol.for("unknown");
      } else if (ts.isSpreadAssignment(prop)) {
        const spread = evalStaticValue(prop.expression, env);
        if (spread && typeof spread === "object") Object.assign(obj, spread);
      }
    }
    return obj;
  }
  if (ts.isPropertyAccessExpression(node)) {
    const base = evalStaticValue(node.expression, env);
    if (base && typeof base === "object" && Object.hasOwn(base, node.name.text)) {
      return base[node.name.text];
    }
    return Symbol.for("unknown");
  }
  if (ts.isElementAccessExpression(node)) {
    const base = evalStaticValue(node.expression, env);
    const key = evalStaticValue(node.argumentExpression, env);
    if (base && typeof base === "object" && typeof key === "string" && Object.hasOwn(base, key)) {
      return base[key];
    }
    return Symbol.for("unknown");
  }
  if (ts.isArrowFunction(node) || ts.isFunctionExpression(node)) {
    return { __fn: node, closure: new Map(env) };
  }
  return Symbol.for("unknown");
}

function isSlotsAddCallee(expr) {
  if (!ts.isPropertyAccessExpression(expr) || expr.name.text !== "add") return false;
  const recv = expr.expression;
  if (ts.isIdentifier(recv) && recv.text === "slots") return true;
  if (ts.isPropertyAccessExpression(recv) && recv.name.text === "slots") return true;
  return false;
}

export function extractSlotIdsFromAst(sourceText, filePath = "client.mjs") {
  const sf = ts.createSourceFile(filePath, sourceText, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS);
  const ids = new Set();
  const rootEnv = new Map();
  const entryFns = [];

  for (const stmt of sf.statements) {
    if (ts.isFunctionDeclaration(stmt) && stmt.name) {
      rootEnv.set(stmt.name.text, { __fn: stmt, closure: rootEnv });
    }
  }

  const walkExpr = (expr, env, depth) => {
    if (!expr || depth > MAX_CALL_DEPTH) return;
    if (ts.isConditionalExpression(expr)) {
      const cond = evalStaticValue(expr.condition, env);
      if (typeof cond !== "symbol") {
        walkExpr(cond ? expr.whenTrue : expr.whenFalse, env, depth);
        return;
      }
      walkExpr(expr.whenTrue, env, depth);
      walkExpr(expr.whenFalse, env, depth);
      return;
    }
    if (ts.isBinaryExpression(expr)) {
      const op = expr.operatorToken.kind;
      if (op === ts.SyntaxKind.AmpersandAmpersandToken) {
        walkExpr(expr.left, env, depth);
        const leftVal = evalStaticValue(expr.left, env);
        if (typeof leftVal === "symbol" || Boolean(leftVal)) walkExpr(expr.right, env, depth);
        return;
      }
      if (op === ts.SyntaxKind.BarBarToken) {
        walkExpr(expr.left, env, depth);
        const leftVal = evalStaticValue(expr.left, env);
        if (typeof leftVal === "symbol" || !leftVal) walkExpr(expr.right, env, depth);
        return;
      }
    }
    if (ts.isCallExpression(expr)) {
      for (const arg of expr.arguments) walkExpr(arg, env, depth);
      if (isSlotsAddCallee(expr.expression) && expr.arguments.length >= 2) {
        const slotVal = evalStaticValue(expr.arguments[0], env);
        if (typeof slotVal === "string" && TARGET_SLOTS.has(slotVal)) {
          const itemVal = evalStaticValue(expr.arguments[1], env);
          const idVal = itemVal && typeof itemVal === "object" ? itemVal.id : null;
          if (typeof idVal === "string" && VALID_WIDGET_ID.test(idVal.trim())) {
            ids.add(idVal.trim());
          }
        }
        return;
      }
      const calleeVal = ts.isIdentifier(expr.expression)
        ? env.get(expr.expression.text)
        : evalStaticValue(expr.expression, env);
      if (calleeVal && typeof calleeVal === "object" && calleeVal.__fn) {
        invokeFn(calleeVal.__fn, calleeVal.closure, expr.arguments, env, depth + 1);
        return;
      }
    }
    ts.forEachChild(expr, (child) => {
      if (ts.isFunctionLike(child)) return;
      walkExpr(child, env, depth);
    });
  };

  const invokeFn = (fnNode, baseEnv, argNodes, callerEnv, depth) => {
    if (!fnNode.body || depth > MAX_CALL_DEPTH) return;
    const localEnv = new Map(baseEnv);
    fnNode.parameters.forEach((param, idx) => {
      if (ts.isIdentifier(param.name)) {
        const argNode = argNodes[idx];
        const val = argNode
          ? evalStaticValue(argNode, callerEnv)
          : param.initializer
            ? evalStaticValue(param.initializer, localEnv)
            : Symbol.for("unknown");
        localEnv.set(param.name.text, val);
      }
    });
    if (ts.isBlock(fnNode.body)) {
      walkStatements(fnNode.body.statements, localEnv, depth);
    } else {
      walkExpr(fnNode.body, localEnv, depth);
    }
  };

  const walkStatements = (stmts, env, depth) => {
    for (const stmt of stmts) {
      if (ts.isFunctionDeclaration(stmt) && stmt.name) {
        env.set(stmt.name.text, { __fn: stmt, closure: env });
      }
    }
    for (const stmt of stmts) {
      if (ts.isReturnStatement(stmt) || ts.isThrowStatement(stmt)) {
        if (stmt.expression) walkExpr(stmt.expression, env, depth);
        break;
      }
      if (ts.isVariableStatement(stmt)) {
        const isExported = stmt.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword);
        for (const decl of stmt.declarationList.declarations) {
          if (decl.initializer) walkExpr(decl.initializer, env, depth);
          if (ts.isIdentifier(decl.name)) {
            const val = decl.initializer ? evalStaticValue(decl.initializer, env) : undefined;
            env.set(decl.name.text, val);
            if (isExported && decl.name.text === "apply" && val && typeof val === "object" && val.__fn) {
              entryFns.push(val);
            }
          }
        }
        continue;
      }
      if (ts.isFunctionDeclaration(stmt)) {
        const isExported = stmt.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword);
        const isDefault = stmt.modifiers?.some((m) => m.kind === ts.SyntaxKind.DefaultKeyword);
        if (isDefault || (isExported && stmt.name?.text === "apply")) {
          entryFns.push({ __fn: stmt, closure: env });
        }
        continue;
      }
      if (ts.isExportAssignment(stmt)) {
        walkExpr(stmt.expression, env, depth);
        const val = evalStaticValue(stmt.expression, env);
        if (val && typeof val === "object" && val.__fn) entryFns.push(val);
        continue;
      }
      if (ts.isExportDeclaration(stmt) && stmt.exportClause && ts.isNamedExports(stmt.exportClause)) {
        for (const el of stmt.exportClause.elements) {
          if (el.name.text === "default" || el.name.text === "apply") {
            const localName = (el.propertyName ?? el.name).text;
            const val = env.get(localName);
            if (val && typeof val === "object" && val.__fn) entryFns.push(val);
          }
        }
        continue;
      }
      if (ts.isIfStatement(stmt)) {
        walkExpr(stmt.expression, env, depth);
        const cond = evalStaticValue(stmt.expression, env);
        if (typeof cond !== "symbol") {
          if (cond) walkStatements([stmt.thenStatement], env, depth);
          else if (stmt.elseStatement) walkStatements([stmt.elseStatement], env, depth);
        } else {
          walkStatements([stmt.thenStatement], env, depth);
          if (stmt.elseStatement) walkStatements([stmt.elseStatement], env, depth);
        }
        continue;
      }
      if (ts.isBlock(stmt)) {
        walkStatements(stmt.statements, new Map(env), depth);
        continue;
      }
      if (ts.isExpressionStatement(stmt)) {
        walkExpr(stmt.expression, env, depth);
        continue;
      }
      ts.forEachChild(stmt, (child) => {
        if (!ts.isFunctionLike(child)) walkExpr(child, env, depth);
      });
    }
  };

  walkStatements(sf.statements, rootEnv, 0);
  for (const fnVal of entryFns) {
    invokeFn(fnVal.__fn, fnVal.closure, [], rootEnv, 1);
  }
  return ids;
}

export function readSlotIdsFromFile(filePath) {
  try {
    const stat = statSync(filePath);
    const cached = fileCache.get(filePath);
    if (cached && cached.mtimeMs === stat.mtimeMs && cached.size === stat.size) {
      return cached.ids;
    }
    const text = readFileSync(filePath, "utf8");
    const ids = extractSlotIdsFromAst(text, filePath);
    fileCache.set(filePath, { mtimeMs: stat.mtimeMs, size: stat.size, ids });
    return ids;
  } catch {
    return new Set();
  }
}
