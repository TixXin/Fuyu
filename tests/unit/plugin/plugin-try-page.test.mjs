import assert from "node:assert/strict";
import { test } from "node:test";
import { readTryQuery, tryFrameHeight, tryPageUrl } from "../../../src/desktop/ui/windows/plugin-try/tryPage.ts";

const ID = "ab".repeat(32);

test("the try window only frames a 64-character lowercase hex package and a known theme", () => {
  assert.deepEqual(readTryQuery(`?window=plugin-try&id=${ID}&theme=light&title=%E8%AF%95%E7%94%A8`), { id: ID, theme: "light", title: "试用" });
  assert.equal(readTryQuery(`?id=${ID.toUpperCase()}`).id, null);
  assert.equal(readTryQuery("?id=../../data/plugins.yml").id, null);
  assert.equal(readTryQuery(`?id=${ID}/../x`).id, null);
  assert.equal(readTryQuery(`?id=${ID}&theme=sepia`).theme, "dark");
});

test("the frame address stays on the protocol's try route with only theme and locale in the hash", () => {
  const url = new URL(tryPageUrl(ID, "light", "fr"));
  assert.equal(url.pathname.endsWith(`/try/${ID}/index.html`), true);
  assert.deepEqual(Object.fromEntries(new URLSearchParams(url.hash.slice(1))), { theme: "light", locale: "zh-CN" });
});

test("height messages are numbers clamped to the frame's range and anything else is ignored", () => {
  assert.equal(tryFrameHeight({ fuyuTry: { height: 480.4 } }), 480);
  assert.equal(tryFrameHeight({ fuyuTry: { height: 10 } }), 120);
  assert.equal(tryFrameHeight({ fuyuTry: { height: 1e9 } }), 1200);
  assert.equal(tryFrameHeight({ fuyuTry: { height: "480" } }), null);
  assert.equal(tryFrameHeight({ fuyuTry: { height: Number.NaN } }), null);
  assert.equal(tryFrameHeight(null), null);
  assert.equal(tryFrameHeight("fuyuTry"), null);
});
