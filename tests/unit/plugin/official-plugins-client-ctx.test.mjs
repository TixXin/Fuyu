import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const OFFICIAL_ROOT = join(ROOT, "plugins/v3/official");
const EXTENSIONS = ["", ".tsx", ".ts", ".jsx", ".js", ".mjs", "/index.tsx", "/index.ts", "/index.js", "/index.mjs"];
const HOST_ONLY_CTX_PROPS = new Set([
  "setTimeout",
  "setInterval",
  "http",
  "storage",
  "secrets",
  "activities",
  "commands",
  "dataDir",
  "settings",
  "rust",
  "files",
  "clipboard",
]);

const repoPath = (path) => relative(ROOT, path).replaceAll("\\", "/");

function resolveImport(from, specifier) {
  if (!specifier.startsWith(".")) return null;
  const base = resolve(dirname(from), specifier);
  for (const extension of EXTENSIONS) {
    const candidate = base + extension;
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  return null;
}

function isContextType(typeNode) {
  if (!typeNode) return false;
  if (ts.isTypeReferenceNode(typeNode)) {
    const name = ts.isIdentifier(typeNode.typeName) ? typeNode.typeName.text : typeNode.typeName.getText();
    return name === "Context" || name === "WindowContext" || name.endsWith(".Context");
  }
  return false;
}

function collectContextNames(source) {
  const names = new Set();
  const visit = (node) => {
    if (ts.isParameter(node) && ts.isIdentifier(node.name)) {
      if (isContextType(node.type) || node.name.text === "ctx") {
        const parent = node.parent;
        if (isContextType(node.type)) {
          names.add(node.name.text);
        } else if (
          (ts.isFunctionDeclaration(parent) && parent.name?.text === "apply") ||
          (ts.isMethodDeclaration(parent) && ts.isIdentifier(parent.name) && parent.name.text === "apply")
        ) {
          names.add(node.name.text);
        }
      }
    }
    if (ts.isParameter(node) && ts.isObjectBindingPattern(node.name) && node.type && ts.isTypeLiteralNode(node.type)) {
      for (const member of node.type.members) {
        if (ts.isPropertySignature(member) && member.name && isContextType(member.type)) {
          const propName = ts.isIdentifier(member.name) ? member.name.text : null;
          if (!propName) continue;
          for (const el of node.name.elements) {
            const key = el.propertyName ? (ts.isIdentifier(el.propertyName) ? el.propertyName.text : null) : (ts.isIdentifier(el.name) ? el.name.text : null);
            if (key === propName && ts.isIdentifier(el.name)) names.add(el.name.text);
          }
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return names;
}

export function scanClientFile(file, text) {
  const kind = file.endsWith(".tsx") || file.endsWith(".jsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS;
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, kind);
  const ctxNames = collectContextNames(source);
  const imports = [];
  const issues = [];
  const lineOf = (node) => source.getLineAndCharacterOfPosition(node.getStart()).line + 1;

  const visit = (node) => {
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      imports.push(node.moduleSpecifier.text);
    }
    if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword && node.arguments[0] && ts.isStringLiteral(node.arguments[0])) {
      imports.push(node.arguments[0].text);
    }
    if (ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression) && ctxNames.has(node.expression.text)) {
      const prop = node.name.text;
      if (HOST_ONLY_CTX_PROPS.has(prop)) {
        issues.push(`${file}:${lineOf(node)} host-only ${node.expression.text}.${prop}`);
      }
    }
    if (ts.isJsxAttribute(node) && node.initializer && ts.isJsxExpression(node.initializer) && node.initializer.expression && ts.isIdentifier(node.initializer.expression)) {
      if (ctxNames.has(node.initializer.expression.text)) {
        issues.push(`${file}:${lineOf(node)} JSX prop ${node.name.getText(source)}={${node.initializer.expression.text}} passes Cordis ctx proxy to React`);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return { imports, issues };
}

function clientEntries(pluginDir) {
  const pkgPath = join(pluginDir, "package.json");
  if (!existsSync(pkgPath)) return [];
  const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
  const client = pkg.fuyu?.client ?? {};
  const srcDir = join(pluginDir, "src");
  if (!existsSync(srcDir)) return [];
  const entries = [];
  for (const outPath of Object.values(client)) {
    if (typeof outPath !== "string") continue;
    const stem = basename(outPath).replace(/\.[^.]+$/, "");
    for (const ext of [".tsx", ".ts", ".jsx", ".js", ".mjs"]) {
      const candidate = join(srcDir, `${stem}${ext}`);
      if (existsSync(candidate)) {
        entries.push(candidate);
        break;
      }
    }
  }
  return entries;
}

test("client ctx scanner catches host-only ctx.setTimeout and JSX ctx props", () => {
  const hostTimer = scanClientFile(
    "sample.ts",
    `import type { Context } from "@fuyu/plugin-base";
export function useDemo(ctx: Context) {
  ctx.setTimeout(() => {}, 100);
}`,
  );
  assert.equal(hostTimer.issues.length, 1);
  assert.match(hostTimer.issues[0], /ctx\.setTimeout/);

  const jsxProp = scanClientFile(
    "sample.tsx",
    `import type { Context } from "@fuyu/plugin-base";
export default function apply(ctx: Context) {
  return () => <Panel ctx={ctx} />;
}`,
  );
  assert.equal(jsxProp.issues.length, 1);
  assert.match(jsxProp.issues[0], /JSX prop ctx=\{ctx\}/);

  const safeHostBridge = scanClientFile(
    "safe.tsx",
    `import type { Context } from "@fuyu/plugin-base";
export default function apply(ctx: Context) {
  return () => <Panel host={ctx.host} />;
}`,
  );
  assert.deepEqual(safeHostBridge.issues, []);
});

test("official plugin client bundles never access host-only ctx properties or pass Cordis ctx as a JSX prop", () => {
  const plugins = readdirSync(OFFICIAL_ROOT, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
  assert.ok(plugins.includes("weather"));
  assert.ok(plugins.includes("calculator"));
  assert.ok(plugins.includes("system-monitor"));

  const allIssues = [];
  let scannedFiles = 0;

  for (const slug of plugins) {
    const stack = clientEntries(join(OFFICIAL_ROOT, slug));
    const seen = new Set();
    while (stack.length) {
      const file = stack.pop();
      if (seen.has(file)) continue;
      seen.add(file);
      scannedFiles += 1;
      const { imports, issues } = scanClientFile(repoPath(file), readFileSync(file, "utf8"));
      allIssues.push(...issues);
      for (const specifier of imports) {
        const target = resolveImport(file, specifier);
        if (target) stack.push(target);
      }
    }
  }

  assert.ok(scannedFiles > 20, `expected to scan official plugin client files, got ${scannedFiles}`);
  assert.deepEqual(allIssues.sort(), []);
});
