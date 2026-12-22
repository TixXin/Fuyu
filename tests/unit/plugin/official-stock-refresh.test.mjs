import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTestHost } from "../../../packages/plugin-base/src/testing/index.mjs";
import { build } from "../../../packages/plugin-cli/src/index.mjs";
import { METHODS } from "../../../plugins/v3/official/stock/src/model.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/stock", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-stock-refresh-"));
const realNow = Date.now;
const SATURDAY = Date.parse("2026-11-28T10:00:00+08:00");
const MOUTAI = { id: "1.600519", code: "600519", name: "贵州茅台", kind: "沪A" };
const VANKE = { id: "0.000002", code: "000002", name: "万科A", kind: "深A" };
let plugin;

before(async () => {
  plugin = (await build(PLUGIN_DIR, { official: true, allowExperimental: true, outDir: join(scratch, "built") })).outDir;
});
afterEach(() => {
  Date.now = realNow;
});
after(() => rmSync(scratch, { recursive: true, force: true }));

function quotesFor(request) {
  const ids = (new URL(request.url).searchParams.get("secids") ?? "").split(",").filter(Boolean);
  const diff = ids.map((id) => ({ f2: 20, f3: 1, f4: 0.2, f12: id.split(".")[1], f13: Number(id.split(".")[0]), f124: 1795657545 }));
  return Response.json({ rc: 0, data: { diff } });
}

const offline = () => {
  throw new TypeError("fetch failed");
};

test("a stock added while quotes are loading gets its own price without waiting for the next open", async (t) => {
  Date.now = () => SATURDAY;
  const host = await createTestHost({ plugin, config: { stocks: [MOUTAI] }, fetch: quotesFor });
  t.after(() => host.stop());
  await host.idle();

  let release;
  const gate = new Promise((resolve) => {
    release = resolve;
  });
  host.fetch.fallback(async (request) => {
    await gate;
    return quotesFor(request);
  });
  const refreshing = host.call(METHODS.refresh);
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(await host.call(METHODS.addStock, { stock: VANKE }), { ok: true, stock: VANKE });
  release();
  await refreshing;
  await host.idle();

  const state = await host.call(METHODS.getState);
  assert.equal(state.quotes[MOUTAI.id].price, 20);
  assert.equal(state.quotes[VANKE.id]?.price, 20);
});
