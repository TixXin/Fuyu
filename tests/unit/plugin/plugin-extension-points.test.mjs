import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { EXTENSION_POINTS } from "@fuyu/plugin-base/protocol";

const features = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const hostCode = readdirSync(features, { recursive: true })
  .map(String)
  .filter((file) => /[\\/]host[\\/].*\.mjs$/.test(file) && !file.includes("test"))
  .map((file) => readFileSync(join(features, file), "utf8"))
  .join("\n");
const docs = readFileSync(new URL("../../../docs/plugins/services-and-slots.md", import.meta.url), "utf8").replace(/\r/g, "");

test("every extension point in EXTENSION_POINTS is provided by a built-in plugin and documented for authors", () => {
  for (const name of EXTENSION_POINTS) {
    assert.ok(hostCode.includes(`"${name}"`), `no built-in plugin's host code names ${name}`);
    assert.match(docs, new RegExp(`\\| \`${name.replace(".", "\\.")}\` \\|`), `${name} is missing from the extension point table in services-and-slots.md`);
  }
  const documented = [...docs.matchAll(/^\| \*\*\d+\. [^|]+\*\* \| `([a-z]+\.[a-z]+)` \|/gm)].map((match) => match[1]);
  assert.deepEqual(documented.sort(), [...EXTENSION_POINTS].sort(), "the docs table and EXTENSION_POINTS list the same extension points");
});
