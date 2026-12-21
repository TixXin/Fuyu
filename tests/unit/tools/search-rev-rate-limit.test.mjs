import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { searchV1 } from "@fuyu/plugin-services";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features", import.meta.url));
const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

test("rapid remote search source rev updates are rate-limited instead of invalidating the search cache on every burst tick", async () => {
  const dir = mkdtempSync(join(tmpdir(), "search-rev-burst-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  let nowMs = 10_000;
  const timers = [];
  const clock = {
    now: () => nowMs,
    setTimeout(fn, ms) {
      const item = { fn, at: nowMs + ms, cancelled: false };
      timers.push(item);
      return {
        unref() {
          return this;
        },
        ref() {
          return this;
        },
        _item: item,
      };
    },
    clearTimeout(handle) {
      if (handle?._item) handle._item.cancelled = true;
    },
    setInterval: globalThis.setInterval.bind(globalThis),
    clearInterval: globalThis.clearInterval.bind(globalThis),
  };
  const host = await startHost({ dir, builtins: BUILTINS, clock, now: () => nowMs, memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();

  let changedCount = 0;
  await host.ctx.plugin({
    name: "watcher",
    apply(ctx) {
      const search = ctx.services.get(searchV1);
      search.on("changed", () => {
        changedCount += 1;
      });
    },
  });

  await host.serviceHub.invoke(
    "extensions.bridge/v1",
    "contribute",
    {
      point: "search.sources/v1",
      id: "burst",
      order: 100,
      command: "__fuyu_ext_cb__:search.sources/v1:burst",
      data: { id: "burst", label: { "zh-CN": "高频", en: "Burst" }, hasItems: true, rev: 0 },
    },
    { plugin: "search" },
  );
  const afterRegister = changedCount;

  for (let rev = 1; rev <= 10; rev += 1) {
    await host.serviceHub.invoke(
      "extensions.bridge/v1",
      "contribute",
      {
        point: "search.sources/v1",
        id: "burst",
        order: 100,
        command: "__fuyu_ext_cb__:search.sources/v1:burst",
        data: { id: "burst", label: { "zh-CN": "高频", en: "Burst" }, hasItems: true, rev },
      },
      { plugin: "search" },
    );
  }
  assert.equal(changedCount - afterRegister, 1, "burst of 10 rev bumps only invalidates once immediately");

  nowMs += 500;
  for (const item of [...timers]) {
    if (!item.cancelled && item.at <= nowMs) {
      item.cancelled = true;
      item.fn();
    }
  }
  assert.equal(changedCount - afterRegister, 2, "trailing rev invalidation fires once after cooldown");
});
