import { assert, createTestHost, test } from "@fuyu/plugin-base/testing";
import { SOURCE_ID, SYMBOLS, symbolItems, symbolSource } from "../src/symbols.ts";

test("the plugin starts even when unified search is switched off", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  await host.idle();
  host.expectStatus("running");
});

test("every symbol is listed with its name in both languages as keywords, and Enter copies the symbol", async () => {
  const source = symbolSource();
  assert.equal(source.id, SOURCE_ID);
  const items = await source.items!({ locale: "en" });
  assert.equal(items.length, SYMBOLS.length);
  const arrow = items.find((item) => item.id === "arrow-right")!;
  assert.equal(arrow.copy, "→");
  assert.match(String(arrow.title), /Right arrow/);
  assert.ok(arrow.keywords!.includes("右箭头"));
  assert.equal(source.run, undefined, "without run, Enter copies the item's copy text");
  assert.match(String(symbolItems("zh-CN")[0]!.title), /右箭头/);
});
