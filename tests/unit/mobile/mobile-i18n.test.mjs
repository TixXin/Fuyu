import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { fill, pickLang, readLangChoice, resolveLang } from "../../../src/mobile/src/i18n/format.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";

test("chinese and english copy have the same keys and no empty strings", () => {
  assert.deepEqual(Object.keys(en).sort(), Object.keys(zh).sort());
  for (const table of [zh, en]) for (const [key, value] of Object.entries(table)) assert.ok(value.trim(), key);
});

test("placeholders match between the two languages", () => {
  const names = (text) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
  for (const key of Object.keys(zh)) assert.deepEqual(names(en[key]), names(zh[key]), key);
});

test("any chinese locale picks chinese, everything else english", () => {
  assert.equal(pickLang(["zh-Hans-CN"]), "zh");
  assert.equal(pickLang(["en-US", "zh-TW"]), "zh");
  assert.equal(pickLang(["ja-JP"]), "en");
  assert.equal(pickLang([]), "en");
});

test("a picked language wins over the phone's, and anything unknown follows the phone", () => {
  assert.equal(resolveLang("en", ["zh-Hans-CN"]), "en");
  assert.equal(resolveLang("zh", ["en-US"]), "zh");
  assert.equal(resolveLang("system", ["zh-Hant-TW"]), "zh");
  assert.equal(resolveLang("system", ["fr-FR"]), "en");
  for (const stored of [null, undefined, "", "ja", 1, { lang: "en" }]) assert.equal(readLangChoice(stored), "system");
  assert.equal(readLangChoice("zh"), "zh");
  assert.equal(readLangChoice("en"), "en");
});

test("fill replaces known placeholders and leaves unknown ones", () => {
  assert.equal(fill("{ms} ms, {x}", { ms: 12 }), "12 ms, {x}");
});
