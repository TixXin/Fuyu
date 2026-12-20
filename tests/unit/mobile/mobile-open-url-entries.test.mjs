import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import ts from "typescript";

const ALLOWED = new Set([
  "src/mobile/src/ui/openLink.ts",
  "src/mobile/app/(tabs)/settings.tsx",
  "src/mobile/app/self-host.tsx",
  "src/mobile/src/ui/settings/LicensesModal.tsx",
]);

function sources(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) out.push(...sources(full));
    else if (/\.tsx?$/.test(name)) out.push(full);
  }
  return out;
}

test("only the confirm step and fixed official addresses call Linking.openURL", () => {
  const offenders = [];
  for (const root of ["src/mobile/src", "src/mobile/app"]) {
    for (const file of sources(root)) {
      const sf = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
      const visit = (node) => {
        const named = ts.isIdentifier(node) && (node.text === "openURL" || node.text === "openBrowserAsync");
        const imported = ts.isImportDeclaration(node) && ["expo-linking", "expo-web-browser"].includes(node.moduleSpecifier.text);
        if (named || imported) {
          const rel = file.split(path.sep).join("/");
          if (!ALLOWED.has(rel)) offenders.push(rel);
        }
        ts.forEachChild(node, visit);
      };
      visit(sf);
    }
  }
  assert.deepEqual(offenders, []);
});
