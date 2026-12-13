import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { SHARED_MODULES } from "@fuyu/plugin-base/protocol";

const rustTable = fileURLToPath(new URL("../../../src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/protocol.rs", import.meta.url));

function servedByRust() {
  const source = readFileSync(rustTable, "utf8");
  return [...source.matchAll(/\("([^"]+)",\s*include_str!\("[^"]*\/client\/shims\/([^"]+)"\)\)/g)].map(([, path, file]) => ({ path, file }));
}

test("the app serves exactly the shared module paths, each from the shim of the same name", () => {
  const served = servedByRust();
  assert.ok(served.length > 0, `no shim table found in ${rustTable}`);
  for (const { path, file } of served) assert.equal(path, `__shared/${file}`);
  assert.deepEqual(served.map(({ path }) => path).sort(), Object.values(SHARED_MODULES).sort());
});
