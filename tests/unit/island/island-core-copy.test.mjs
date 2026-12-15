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
const SETTINGS_WINDOW_ONLY = /^(settings|onboarding)\.tsx?$/;

const NON_SETTINGS_WINDOWS = [
  "src/desktop/ui/windows/island/IslandApp.tsx",
  "src/desktop/ui/windows/translation/TranslationWindow.tsx",
  "src/desktop/ui/windows/clipboard/ClipboardWindow.tsx",
  "src/desktop/ui/windows/clipboard/ClipboardPreviewWindow.tsx",
  "src/desktop/ui/windows/screenshot/ScreenshotOverlay.tsx",
  "src/desktop/ui/windows/screenshot/PinWindow.tsx",
  "src/desktop/ui/windows/tray-menu/TrayMenuWindow.tsx",
  "src/desktop/ui/windows/drag-grid/DragGridWindow.tsx",
  "src/desktop/ui/windows/plugin-window/PluginWindowApp.tsx",
  "src/desktop/ui/windows/taskbar-lyrics/TaskbarLyricsWindow.tsx",
  "src/desktop/ui/windows/side-dock/SideDockWindow.tsx",
  "src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp.tsx",
  "src/desktop/ui/features/todos/TodosGate.tsx",
  "src/desktop/ui/windowServicesLoader.ts",
];

const NON_ONBOARDING_WINDOWS = NON_SETTINGS_WINDOWS.filter(
  (entry) => entry !== "src/desktop/ui/windows/island/IslandApp.tsx" && entry !== "src/desktop/ui/features/todos/TodosGate.tsx",
);

const repoPath = (path) => relative(ROOT, path).replaceAll("\\", "/");

function nonSettingsEntries() {
  const entries = NON_SETTINGS_WINDOWS.map((entry) => join(ROOT, entry)).filter((entry) => existsSync(entry));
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

function scanSource(file, text) {
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const imports = [];
  const settingsReads = [];
  const syncReads = [];
  const onboardingReads = [];
  const settingsAliases = new Set();
  const lineOf = (node) => source.getLineAndCharacterOfPosition(node.getStart()).line + 1;

  const visit = (node) => {
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      imports.push(node.moduleSpecifier.text);
    }
    if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword && node.arguments[0] && ts.isStringLiteral(node.arguments[0])) {
      imports.push(node.arguments[0].text);
    }
    if (ts.isPropertyAccessExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const slice = node.expression.name.text;
      if (slice === "settings") settingsReads.push({ key: node.name.text, line: lineOf(node) });
      else if (slice === "sync") syncReads.push({ key: node.name.text, line: lineOf(node) });
      else if (slice === "onboarding") onboardingReads.push({ key: node.name.text, line: lineOf(node) });
    }
    if (ts.isVariableDeclaration(node) && node.initializer && ts.isPropertyAccessExpression(node.initializer) && node.initializer.name.text === "settings") {
      if (ts.isObjectBindingPattern(node.name)) {
        for (const el of node.name.elements) {
          const prop = el.propertyName ? el.propertyName.getText(source) : el.name.getText(source);
          settingsReads.push({ key: prop, line: lineOf(el) });
        }
      } else if (ts.isIdentifier(node.name)) {
        settingsAliases.add(node.name.text);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);

  if (settingsAliases.size > 0) {
    const visitAliases = (node) => {
      if (ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression) && settingsAliases.has(node.expression.text)) {
        settingsReads.push({ key: node.name.text, line: lineOf(node) });
      }
      ts.forEachChild(node, visitAliases);
    };
    visitAliases(source);
  }

  return { imports, settingsReads, syncReads, onboardingReads };
}

function reachableFiles(entries) {
  const seen = new Set();
  const stack = [...entries];
  const reads = new Map();
  while (stack.length) {
    const file = stack.pop();
    if (seen.has(file)) continue;
    seen.add(file);
    const scanned = scanSource(file, readFileSync(file, "utf8"));
    reads.set(file, scanned);
    for (const specifier of scanned.imports) {
      const target = resolveImport(file, specifier);
      if (target && !repoPath(target).startsWith("src/desktop/ui/i18n/")) stack.push(target);
    }
  }
  return reads;
}

test("copy scanner catches direct, destructured, aliased settings reads and sync/onboarding reads", () => {
  const sample = `
    export function Demo(t: any) {
      const { agent } = t.settings;
      const s = t.settings;
      return [t.settings.todo, agent, s.clipboard, t.sync.title, t.onboarding.title];
    }
  `;
  const scanned = scanSource("sample.ts", sample);
  assert.deepEqual(
    scanned.settingsReads.map((item) => item.key).sort(),
    ["agent", "clipboard", "todo"],
  );
  assert.deepEqual(scanned.syncReads.map((item) => item.key), ["title"]);
  assert.deepEqual(scanned.onboardingReads.map((item) => item.key), ["title"]);
});

test("non-settings windows read only the settings copy that ships in the core slice and never read sync copy", () => {
  const core = new Set(Object.keys(coreEn.settings));
  const settingsOnly = new Set(Object.keys(fullSettings).filter((key) => !core.has(key)));
  assert.ok(settingsOnly.has("agent"), "the agent settings copy is expected to live outside the core slice");

  const reads = reachableFiles(nonSettingsEntries());
  assert.ok(reads.has(join(FEATURES, "agent-status/plugin/island.tsx")));
  assert.ok(reads.has(join(FEATURES, "agent-status/AgentArrangeButton.tsx")));
  assert.ok(reads.has(join(ROOT, "src/desktop/ui/windows/island/IslandHoverPreview.tsx")));
  assert.ok(reads.has(join(FEATURES, "messages/plugin/runners.tsx")));
  assert.ok(reads.has(join(ROOT, "src/desktop/ui/windows/tray-menu/TrayMenuWindow.tsx")));
  assert.ok(reads.has(join(ROOT, "src/desktop/ui/windows/clipboard/ClipboardWindow.tsx")));

  const offenders = [];
  for (const [file, { settingsReads, syncReads }] of reads) {
    for (const { key, line } of settingsReads) {
      if (settingsOnly.has(key)) offenders.push(`${repoPath(file)}:${line} settings.${key}`);
    }
    for (const { key, line } of syncReads) {
      offenders.push(`${repoPath(file)}:${line} sync.${key}`);
    }
  }
  assert.deepEqual(offenders.sort(), [], "non-settings windows load only core copy, so these reads are undefined at runtime; move the strings into a core section");
});

test("windows without the onboarding slice never read onboarding copy", () => {
  const entries = NON_ONBOARDING_WINDOWS.map((entry) => join(ROOT, entry)).filter((entry) => existsSync(entry));
  const reads = reachableFiles(entries);
  const offenders = [];
  for (const [file, { onboardingReads }] of reads) {
    for (const { key, line } of onboardingReads) {
      offenders.push(`${repoPath(file)}:${line} onboarding.${key}`);
    }
  }
  assert.deepEqual(offenders.sort(), [], "these windows do not preload the onboarding slice");
});
