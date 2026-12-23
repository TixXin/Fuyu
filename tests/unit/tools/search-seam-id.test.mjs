import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

test("a built-in search source is told which entry is wanted when one is opened again by its id", async () => {
  const dir = mkdtempSync(join(tmpdir(), "search-seam-id-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS, memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const asked = [];
  const ran = [];
  await host.ctx.plugin({
    name: "notes",
    apply: (ctx) => {
      ctx.inject(["search.sources"], (inner) => {
        inner.searchSources.register({
          id: "notes",
          label: { "zh-CN": "笔记", en: "Notes" },
          search: (params) => (asked.push(params), params.id === "n-1" ? [{ id: "n-1", title: "Kept" }] : []),
          run: (item) => (ran.push(item.id), {}),
        });
      });
    },
  });
  await host.settle();
  await host.serviceHub.callFromWindow({ service: "search/v1", method: "run", params: { source: "notes", id: "n-1", title: "Kept", text: "", locale: "en" } }, "main").catch(() => null);
  assert.equal(asked.at(-1)?.id, "n-1");
  assert.deepEqual(ran, ["n-1"]);
});
