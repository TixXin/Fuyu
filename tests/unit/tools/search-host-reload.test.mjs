import assert from "node:assert/strict";
import { test } from "node:test";
import { calculatorSearchSource } from "../../../plugins/v3/official/calculator/src/searchSource.ts";
import { esArgs } from "../../../plugins/v3/official/file-search/src/model.ts";
import { fileSearchSource } from "../../../plugins/v3/official/file-search/src/searchSource.ts";
import { CATALOG_WAIT_MS, createSearchRegistry } from "../../../src/desktop/ui/features/search/host/registry.mjs";

const schedule = (callback, ms) => {
  const timer = setTimeout(callback, ms);
  return () => clearTimeout(timer);
};
const settled = () => new Promise((resolve) => setTimeout(resolve, 10));
const label = { "zh-CN": "来源", en: "Source" };

test("items that arrived late are not handed out hours afterwards", async () => {
  let time = 0;
  let loads = 0;
  let answer = null;
  const waits = [];
  const registry = createSearchRegistry({
    now: () => time,
    schedule: (callback, ms) => {
      waits.push({ callback, ms });
      return () => {};
    },
  });
  registry.register({ id: "slow", label, cacheMs: 0, items: () => {
    loads += 1;
    return new Promise((resolve) => (answer = resolve));
  } });
  const first = registry.catalog({ locale: "en" });
  await settled();
  waits.find((wait) => wait.ms === CATALOG_WAIT_MS).callback();
  assert.deepEqual((await first).items, []);
  answer([{ id: "old", title: "Old" }]);
  await settled();

  time += 3 * 3_600_000;
  const later = registry.catalog({ locale: "en" });
  await settled();
  assert.equal(loads, 2, "the source was not asked again");
  answer([{ id: "new", title: "New" }]);
  assert.deepEqual((await later).items.map((item) => item.id), ["new"]);
});

test("an older load that finishes last does not bring a deleted item back", async () => {
  const loads = [];
  const registry = createSearchRegistry({ schedule });
  registry.register({ id: "apps", label, items: () => new Promise((resolve, reject) => loads.push({ resolve, reject })), run: () => ({}) });
  const first = registry.catalog({ locale: "en" });
  await settled();
  registry.changed("apps");
  const second = registry.catalog({ locale: "en" });
  await settled();
  loads[1].resolve([{ id: "kept", title: "Kept" }]);
  await second;
  registry.changed("apps");
  loads[0].resolve([{ id: "kept", title: "Kept" }, { id: "gone", title: "Gone" }]);
  assert.deepEqual((await first).items.map((item) => item.id), ["kept"]);
  await assert.rejects(registry.run({ source: "apps", id: "gone", locale: "en" }), { code: "not-found" });
});

function pinnedFiles(paths) {
  const opened = [];
  const hits = paths.map((path) => ({ path, name: path.split("/").pop(), folder: path.slice(0, path.lastIndexOf("/")) }));
  const registry = createSearchRegistry({ schedule });
  registry.register(
    fileSearchSource(
      async (text) => hits.filter((hit) => hit.name.includes(text)),
      async (path) => void opened.push(path),
      async () => undefined,
      async (path) => hits.find((hit) => hit.path === path) ?? null,
    ),
  );
  const run = (id, title) => registry.run({ source: "@fuyu/file-search", id, title, text: "", locale: "en" });
  return { opened, run };
}

test("a pinned file opens after a restart even when many files share its name", async () => {
  const { opened, run } = pinnedFiles(Array.from({ length: 30 }, (_, index) => `/code/p${index}/README.md`));
  await run("/code/p29/README.md", "README.md");
  assert.deepEqual(opened, ["/code/p29/README.md"]);
  await assert.rejects(run("/code/p99/README.md", "README.md"), { code: "not-found" });
});

test("a pinned file with a one-letter name opens after a restart", async () => {
  const { opened, run } = pinnedFiles(["/docs/中"]);
  await run("/docs/中", "中");
  assert.deepEqual(opened, ["/docs/中"]);
});

test("a pinned sum gives its result again after a restart", async () => {
  const registry = createSearchRegistry({ schedule });
  registry.register(calculatorSearchSource({ digits: () => 10, rates: () => ({}), wantRates: () => undefined }));
  const result = await registry.run({ source: "@fuyu/calculator", id: "calc:1+1", title: "1+1 = 2", text: "", locale: "en" });
  assert.equal(result.copy, "2");
});

test("looking for one file asks Everything for its folder only", () => {
  assert.deepEqual(esArgs("read me.md", 200, "C:\\my docs"), ["-n", "201", "-cp", "65001", "-parent", "C:\\my docs", "read", "me.md"]);
  assert.deepEqual(esArgs("a", 200, "C:"), ["-n", "201", "-cp", "65001", "-parent", "C:\\", "a"]);
});
