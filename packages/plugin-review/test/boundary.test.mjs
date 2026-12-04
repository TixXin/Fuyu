import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, realpathSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const root = fileURLToPath(new URL("..", import.meta.url));
const sharedExecutable = realpathSync(fileURLToPath(new URL("../../plugin-manifest/src/executable.mjs", import.meta.url)));
const ALLOWED = ["@fuyu/plugin-manifest", "@fuyu/plugin-review"];
const DRY_RUN_ALLOWED = [...ALLOWED, "@fuyu/plugin-base"];
const APP_ALLOWED = [...ALLOWED, "@fuyu/plugin-services"];
const allowed = (specifier, packages) => /^(node:|\.\.?\/)/.test(specifier) || packages.some((name) => specifier === name || specifier.startsWith(`${name}/`));

function files(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return files(path);
    return /\.(mjs|mts)$/.test(entry.name) ? [path] : [];
  });
}

test("@fuyu/plugin-review imports nothing from the app, only Node and the allowed packages", () => {
  const strays = [];
  const dryRunDir = join(root, "src", "dry-run");
  const appDir = join(root, "src", "app");
  for (const file of files(join(root, "src"))) {
    const text = readFileSync(file, "utf8");
    const inDryRun = !relative(dryRunDir, file).startsWith("..");
    const inApp = !relative(appDir, file).startsWith("..");
    for (const [, specifier] of text.matchAll(/(?:from|import)\s*\(?\s*["']([^"']+)["']/g)) {
      const resolved = specifier.startsWith(".") ? join(file, "..", specifier) : null;
      const allowedShared = resolved !== null && existsSync(resolved) && realpathSync(resolved) === sharedExecutable;
      const outside = resolved !== null && !allowedShared && relative(root, resolved).startsWith("..");
      const intoDryRun = !inDryRun && resolved !== null && !relative(dryRunDir, resolved).startsWith("..");
      if (outside || intoDryRun || !allowed(specifier, inDryRun ? DRY_RUN_ALLOWED : inApp ? APP_ALLOWED : ALLOWED)) strays.push(`${relative(root, file)}: ${specifier}`);
    }
  }
  assert.deepEqual(strays, []);
});
