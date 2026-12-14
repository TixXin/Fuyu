import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { EXTENSION_POINTS } from "@fuyu/plugin-base/protocol";
import { BUILTIN_SEAM_SERVICES } from "../../../packages/plugin-base/src/app/builtinSeam.mjs";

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

async function namesProvided(dir, builtins) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins, memorySampling: false });
  try {
    await host.settle();
    const { store } = host.ctx.reflect;
    const services = new Set(host.services().map((service) => service.name));
    return Object.getOwnPropertySymbols(store).map((key) => store[key].name).filter((name) => !services.has(name));
  } finally {
    await host.stop();
  }
}

test("every seam the built-in plugins really provide is in EXTENSION_POINTS, so a plugin using it is kept in the main host", async () => {
  const scratch = mkdtempSync(join(tmpdir(), "fuyu-seam-names-"));
  try {
    const own = new Set(await namesProvided(join(scratch, "bare"), null));
    const added = (await namesProvided(join(scratch, "full"), features)).filter((name) => !own.has(name));
    assert.deepEqual([...new Set(added)].sort(), [...EXTENSION_POINTS].sort());
    assert.deepEqual(Object.keys(BUILTIN_SEAM_SERVICES).sort(), EXTENSION_POINTS.map((name) => `${name}/v1`).sort());
  } finally {
    rmSync(scratch, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
});
