import assert from "node:assert/strict";
import { test } from "node:test";
import { looksEnglish } from "../../../src/desktop/ui/features/screenshot/ocrLanguage.ts";

test("an English paragraph counts as English, even when it was read badly", () => {
  assert.equal(looksEnglish("The quick brown foxjumps ove r the lazy dog"), true);
  assert.equal(looksEnglish("Café déjà vu, encore une fois"), true);
});

test("Chinese and mostly Chinese text does not", () => {
  assert.equal(looksEnglish("截图里没有识别到文字"), false);
  assert.equal(looksEnglish("发票 Invoice 2026 年，合计金额见下表，请在本月内完成付款"), false);
});

test("a few letters or only numbers are not enough to say", () => {
  assert.equal(looksEnglish("OK"), false);
  assert.equal(looksEnglish("2026-12-06 12:30:00"), false);
  assert.equal(looksEnglish(""), false);
});

test("mostly English with a little Chinese still counts", () => {
  assert.equal(looksEnglish("Settings 设置: open the language page first"), true);
});
