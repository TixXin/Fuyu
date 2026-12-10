import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { coreEn } from "../../../src/desktop/ui/i18n/locales/core-en.ts";
import { settings as fullSettings } from "../../../src/desktop/ui/i18n/locales/settings-en.ts";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const FEATURES = join(ROOT, "src/desktop/ui/features");
const EXTENSIONS = ["", ".ts", ".tsx", "/index.ts", "/index.tsx"];
const SETTINGS_WINDOW_ONLY = /^settings\.tsx?$/;

const repoPath = (path) => relative(ROOT, path).replaceAll("\\", "/");

function islandEntries() {
  const entries = [join(ROOT, "src/desktop/ui/windows/island/IslandApp.tsx")];
  for (const feature of readdirSync(FEATURES)) {
    const dir = join(FEATURES, feature, "plugin");
    if (!existsSync(dir)) continue;
    for (const name of readdirSync(dir)) {
      if (/\.tsx?$/.test(name) && !SETTINGS_WINDOW_ONLY.test(name)) entries.push(join(dir, name));
    }
  }
  return entries;
}

function resolveImport(from, specifier) {
  if (!specifier.startsWith(".")) return null;
  const base = resolve(dirname(from), specifier);
  for (const extension of EXTENSIONS) {
    const path = base + extension;
    if (/\.tsx?$/.test(path) && existsSync(path) && statSync(path).isFile()) return path;
  }
  return null;
}

function scan(file) {
  const source = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true, file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const imports = [];
  const settingsReads = [];
  const visit = (node) => {
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      imports.push(node.moduleSpecifier.text);
    }
    if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword && node.arguments[0] && ts.isStringLiteral(node.arguments[0])) {
      imports.push(node.arguments[0].text);
    }
    if (ts.isPropertyAccessExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === "settings") {
      const line = source.getLineAndCharacterOfPosition(node.getStart()).line + 1;
      settingsReads.push({ key: node.name.text, line });
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return { imports, settingsReads };
}

function islandReachableFiles() {
  const seen = new Set();
  const stack = islandEntries();
  const reads = new Map();
  while (stack.length) {
    const file = stack.pop();
    if (seen.has(file)) continue;
    seen.add(file);
    const { imports, settingsReads } = scan(file);
    reads.set(file, settingsReads);
    for (const specifier of imports) {
      const target = resolveImport(file, specifier);
      if (target && !repoPath(target).startsWith("src/desktop/ui/i18n/")) stack.push(target);
    }
  }
  return reads;
}

test("island-side code reads only the settings copy that ships in the core slice", () => {
  const core = new Set(Object.keys(coreEn.settings));
  const settingsOnly = new Set(Object.keys(fullSettings).filter((key) => !core.has(key)));
  assert.ok(settingsOnly.has("agent"), "the agent settings copy is expected to live outside the core slice");

  const reads = islandReachableFiles();
  assert.ok(reads.has(join(FEATURES, "agent-status/plugin/island.tsx")));
  assert.ok(reads.has(join(FEATURES, "agent-status/AgentArrangeButton.tsx")));
  assert.ok(reads.has(join(ROOT, "src/desktop/ui/windows/island/IslandHoverPreview.tsx")));
  assert.ok(reads.has(join(ROOT, "src/desktop/ui/lib/integration-health/useIntegrationHealthNotices.ts")));

  const offenders = [];
  for (const [file, list] of reads) {
    for (const { key, line } of list) {
      if (settingsOnly.has(key)) offenders.push(`${repoPath(file)}:${line} settings.${key}`);
    }
  }
  assert.deepEqual(offenders.sort(), [], "the island window loads only core copy, so these reads are undefined at runtime; move the strings into a core section");
});
