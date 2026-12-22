import assert from "node:assert/strict";
import test from "node:test";
import { clipboardCoreEn } from "../../../src/mobile/src/i18n/clipboardCoreEn.ts";
import { clipboardCoreZh } from "../../../src/mobile/src/i18n/clipboardCoreZh.ts";
import { computerCoreEn } from "../../../src/mobile/src/i18n/computerCoreEn.ts";
import { computerCoreZh } from "../../../src/mobile/src/i18n/computerCoreZh.ts";
import { diagnosticsModeEn } from "../../../src/mobile/src/i18n/diagnosticsModeEn.ts";
import { diagnosticsModeZh } from "../../../src/mobile/src/i18n/diagnosticsModeZh.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { fill, pickLang, readLangChoice, resolveLang } from "../../../src/mobile/src/i18n/format.ts";
import { pairingEn } from "../../../src/mobile/src/i18n/pairingEn.ts";
import { pairingZh } from "../../../src/mobile/src/i18n/pairingZh.ts";
import { todosEn } from "../../../src/mobile/src/i18n/todosEn.ts";
import { todosZh } from "../../../src/mobile/src/i18n/todosZh.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";

test("chinese and english copy have the same keys and no empty strings", () => {
  assert.deepEqual(Object.keys(en).sort(), Object.keys(zh).sort());
  for (const table of [zh, en]) for (const [key, value] of Object.entries(table)) assert.ok(value.trim(), key);
});

test("split early-page i18n slices stay aligned and preserve every key in zh and en", () => {
  const slices = [
    ["pairing", pairingZh, pairingEn],
    ["todos", todosZh, todosEn],
    ["diagnosticsMode", diagnosticsModeZh, diagnosticsModeEn],
    ["clipboardCore", clipboardCoreZh, clipboardCoreEn],
    ["computerCore", computerCoreZh, computerCoreEn],
  ];
  const seen = new Set();
  for (const [name, sliceZh, sliceEn] of slices) {
    assert.deepEqual(Object.keys(sliceEn).sort(), Object.keys(sliceZh).sort(), name);
    for (const [key, value] of Object.entries(sliceZh)) {
      assert.equal(seen.has(key), false, `duplicate key ${key} in ${name}`);
      seen.add(key);
      assert.equal(zh[key], value, `zh.${key}`);
      assert.equal(en[key], sliceEn[key], `en.${key}`);
    }
  }
  assert.equal(seen.size, 272);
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
