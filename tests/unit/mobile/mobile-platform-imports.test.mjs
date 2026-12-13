import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../../src/mobile");

function walk(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    if (entry.name === "node_modules") return [];
    const path = join(dir, entry.name);
    return entry.isDirectory() ? walk(path) : [path];
  });
}

const files = ["app", "src", "modules"].flatMap((name) => {
  try {
    return walk(join(root, name));
  } catch {
    return [];
  }
}).filter((path) => /\.(ts|tsx)$/.test(path));

const platformBases = new Set(files.filter((path) => /\.(native|ios|android|web)\.tsx?$/.test(path)).map((path) => path.replace(/\.(native|ios|android|web)\.tsx?$/, "")));

test("modules that have platform specific siblings are never imported with a file extension", () => {
  assert.ok(platformBases.size >= 3);
  const bad = [];
  for (const file of files) {
    const text = readFileSync(file, "utf8");
    for (const match of text.matchAll(/(?:from|import|require\()\s*["'](\.[^"']+)["']/g)) {
      const specifier = match[1];
      if (!/\.tsx?$/.test(specifier) || /\.(native|ios|android|web)\.tsx?$/.test(specifier)) continue;
      if (platformBases.has(resolve(dirname(file), specifier.replace(/\.tsx?$/, "")))) bad.push(`${file.slice(root.length + 1)}: ${specifier}`);
    }
  }
  assert.deepEqual(bad, []);
});

test("every platform file has a base file so imports without extension resolve everywhere", () => {
  const all = new Set(files);
  const missing = [...platformBases].filter((base) => !all.has(`${base}.ts`) && !all.has(`${base}.tsx`));
  assert.deepEqual(missing.map((path) => path.slice(root.length + 1)), []);
});
