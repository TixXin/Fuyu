import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { searchV1 } from "@fuyu/plugin-services";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { RATES_URL } from "../../../plugins/v3/official/calculator/src/currency.ts";
import { FIRST_WAIT_MS } from "../../../src/desktop/ui/features/search/host/registry.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const CALCULATOR = fileURLToPath(new URL("../../../plugins/v3/official/calculator", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function until(check, ms = 3000) {
  const deadline = Date.now() + ms;
  while (!check() && Date.now() < deadline) await sleep(10);
  return check();
}

test("an official plugin installed from its package adds its source once the search plugin is there", async () => {
  const dir = mkdtempSync(join(tmpdir(), "search-official-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const realFetch = globalThis.fetch;
  let rateFetches = 0;
  globalThis.fetch = async (url) => {
    if (String(url) !== RATES_URL) return new Response("offline", { status: 503 });
    rateFetches += 1;
    await sleep(FIRST_WAIT_MS + 100);
    return Response.json({ result: "success", time_last_update_unix: 1765400000, rates: { USD: 1, CNY: 7.1 } });
  };
  cleanup.push(() => void (globalThis.fetch = realFetch));
  const packed = await pack(CALCULATOR, { official: true, allowExperimental: false, outDir: join(dir, "built"), packDir: join(dir, "packed") });
  const hostDir = join(dir, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const host = await startHost({ dir: hostDir, builtins: BUILTINS, appVersion: "0.4.0" });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.equal(host.status().find((item) => item.id === "@fuyu/calculator")?.state, "dormant");
  let service;
  await host.ctx.plugin({ name: "asker", apply: (ctx) => void (service = ctx.services.get(searchV1)) });
  let answer = null;
  const deadline = Date.now() + 3000;
  while (Date.now() < deadline) {
    answer = await service.query({ seq: 1, text: "(3+4)*2", locale: "en" });
    if (answer.items.length > 0) break;
    await sleep(20);
  }
  assert.equal(host.status().find((item) => item.id === "@fuyu/calculator")?.state, "running");
  assert.deepEqual(answer.items.map((item) => [item.source, item.title, item.score]), [["@fuyu/calculator", "(3+4)*2 = 14", 1]]);
  assert.deepEqual(await service.run({ source: "@fuyu/calculator", id: answer.items[0].id, locale: "en" }), { keepOpen: false, message: null, page: null, copy: "14" });

  const late = [];
  service.on("results", (payload) => void late.push(payload));
  const titles = async (seq, text) => {
    const first = await service.query({ seq, text, locale: "zh-CN" });
    if (first.pending.length > 0) await until(() => late.some((payload) => payload.seq === seq));
    return [...first.items, ...late.filter((payload) => payload.seq === seq).flatMap((payload) => payload.items)].map((item) => [item.source, item.title]);
  };
  assert.deepEqual(await titles(2, "1+2"), [["@fuyu/calculator", "1+2 = 3"]]);
  assert.deepEqual(await titles(3, "5 ft to m"), [["@fuyu/calculator", "5 ft to m = 1.524 米"]]);
  assert.deepEqual(await titles(4, "100 usd to cny"), [["@fuyu/calculator", "100 usd to cny = 710.00 CNY"]], "the first currency search waits for the rates");
  assert.deepEqual(await titles(5, "100 usd to cny"), [["@fuyu/calculator", "100 usd to cny = 710.00 CNY"]]);
  assert.equal(rateFetches, 1);
});
