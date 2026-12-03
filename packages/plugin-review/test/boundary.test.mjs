import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, realpathSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const root = fileURLToPath(new URL("..", import.meta.url));
const sharedExecutable = realpathSync(fileURLToPath(new URL("../../plugin-manifest/src/executable.mjs", import.meta.url)));
const ALLOWED = [/^node:/, /^\.\.?\//, /^@fuyu\/plugin-(manifest|review)(\/|$)/];
const DRY_RUN_ALLOWED = [...ALLOWED, /^@fuyu\/plugin-(base|services)(\/|$)/];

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
  for (const file of files(join(root, "src"))) {
    const text = readFileSync(file, "utf8");
    const inDryRun = !relative(dryRunDir, file).startsWith("..");
    for (const [, specifier] of text.matchAll(/(?:from|import)\s*\(?\s*["']([^"']+)["']/g)) {
      const resolved = specifier.startsWith(".") ? join(file, "..", specifier) : null;
      const allowedShared = resolved !== null && existsSync(resolved) && realpathSync(resolved) === sharedExecutable;
      const outside = resolved !== null && !allowedShared && relative(root, resolved).startsWith("..");
      const intoDryRun = !inDryRun && resolved !== null && !relative(dryRunDir, resolved).startsWith("..");
      if (outside || intoDryRun || !(inDryRun ? DRY_RUN_ALLOWED : ALLOWED).some((pattern) => pattern.test(specifier))) strays.push(`${relative(root, file)}: ${specifier}`);
    }
  }
  assert.deepEqual(strays, []);
});
