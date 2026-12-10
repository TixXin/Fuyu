import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { searchV1 } from "@fuyu/plugin-services";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const CALCULATOR = fileURLToPath(new URL("../../../plugins/v3/official/calculator", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

test("an official plugin installed from its package adds its source once the search plugin is there", async () => {
  const dir = mkdtempSync(join(tmpdir(), "search-official-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const packed = await pack(CALCULATOR, { official: true, allowExperimental: false, outDir: join(dir, "built"), packDir: join(dir, "packed") });
  const hostDir = join(dir, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const host = await startHost({ dir: hostDir, builtins: BUILTINS, appVersion: "0.4.0" });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.equal(host.status().find((item) => item.id === "@fuyu/calculator")?.state, "running");
  let service;
  await host.ctx.plugin({ name: "asker", apply: (ctx) => void (service = ctx.services.get(searchV1)) });
  let answer = null;
  const deadline = Date.now() + 3000;
  while (Date.now() < deadline) {
    answer = await service.query({ seq: 1, text: "(3+4)*2", locale: "en" });
    if (answer.items.length > 0) break;
    await sleep(20);
  }
  assert.deepEqual(answer.items.map((item) => [item.source, item.title, item.score]), [["@fuyu/calculator", "(3+4)*2 = 14", 1]]);
  assert.deepEqual(await service.run({ source: "@fuyu/calculator", id: answer.items[0].id, locale: "en" }), { keepOpen: false, message: null, page: null, copy: "14" });
});
