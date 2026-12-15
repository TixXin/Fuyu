import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { check, compareShellImports, scanShellImports } from "../../scripts/check/check-shell-imports.mjs";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));

function writeFiles(root, files) {
  for (const [rel, content] of Object.entries(files)) {
    const full = join(root, ...rel.split("/"));
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, content, "utf8");
  }
}

test("check-shell-imports passes on the real repository", () => {
  assert.deepEqual(check(ROOT), []);
});

test("scanShellImports allows L0 features and glob imports but flags non-L0 shell imports", () => {
  const temp = mkdtempSync(join(tmpdir(), "fuyu-shell-imports-"));
  try {
    writeFiles(temp, {
      "src/desktop/ui/features/plugin-kernel/slots.ts": "export const slots = 1;\n",
      "src/desktop/ui/features/updater/api.ts": "export const version = '1';\n",
      "src/desktop/ui/features/calendar/api.ts": "export const events = [];\n",
      "src/desktop/ui/features/plugin-kernel/leak.ts": 'import { events } from "../calendar/api";\nexport { events };\n',
      "src/desktop/ui/windows/onboarding/Ok.tsx": 'import { version } from "../../features/updater/api";\nimport { slots } from "../../features/plugin-kernel/slots";\nconst mods = import.meta.glob("../../features/*/plugin/onboarding.tsx");\nexport { version, slots, mods };\n',
      "src/desktop/ui/windows/tray-menu/Bad.tsx": 'import { events } from "../../features/calendar/api";\nexport { events };\n',
      "src/desktop/ui/windows/clipboard/Own.tsx": 'import { events } from "../../features/calendar/api";\nexport { events };\n',
    });
    const allowlist = {
      l0Features: ["plugin-kernel", "updater"],
      featureWindows: ["clipboard"],
      legacyEdges: [],
    };
    const found = scanShellImports(temp, allowlist);
    assert.deepEqual(found, [
      "src/desktop/ui/features/plugin-kernel/leak.ts -> src/desktop/ui/features/calendar/api.ts",
      "src/desktop/ui/windows/tray-menu/Bad.tsx -> src/desktop/ui/features/calendar/api.ts",
    ]);
    const errors = compareShellImports(found, allowlist);
    assert.equal(errors.length, 2);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
});

test("compareShellImports rejects stale legacyEdges and unsorted allowlist entries", () => {
  const errors = compareShellImports([], {
    l0Features: ["updater", "plugin-kernel"],
    legacyEdges: ["src/desktop/ui/main.tsx -> src/desktop/ui/features/todos/TodosGate.tsx"],
  });
  assert.equal(errors.length, 2);
  assert.ok(errors.some((line) => line.includes("l0Features")));
  assert.ok(errors.some((line) => line.includes("TodosGate.tsx")));
});
