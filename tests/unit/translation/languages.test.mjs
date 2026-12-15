import assert from "node:assert/strict";
import test from "node:test";
import {
  TRANSLATION_LANGUAGES,
  changeSourceLanguage,
  changeTargetLanguage,
  formatDirection,
  isValidDirection,
  normalizeDirection,
  parseDirection,
  swapDirection,
} from "../../../src/desktop/ui/lib/ai-services/languages.ts";
import { normalizeTranslationSettings } from "../../../src/desktop/ui/lib/ai-services/storage.ts";
import {
  getPanelDraft,
  hasTranslationContent,
  resetPanelDraft,
  subscribePanelDraft,
  updatePanelDraft,
} from "../../../src/desktop/ui/features/translation/panelDraft.ts";

test("legacy direction values round-trip without changing behavior", () => {
  assert.equal(normalizeDirection("auto"), "auto");
  assert.equal(normalizeDirection("zh-en"), "zh-en");
  assert.equal(normalizeDirection("en-zh"), "en-zh");
  assert.deepEqual(parseDirection("auto"), { source: "auto", target: "auto" });
  assert.deepEqual(parseDirection("zh-en"), { source: "zh", target: "en" });
  assert.deepEqual(parseDirection("en-zh"), { source: "en", target: "zh" });
});

test("language pairs support auto source and explicit pairs while rejecting invalid values", () => {
  assert.ok(TRANSLATION_LANGUAGES.length >= 12);
  for (const valid of ["ja-zh", "auto-fr", "zh-ja", "en-de", "ko-zh", "auto-es", "zh-zht"]) {
    assert.equal(isValidDirection(valid), true, valid);
    assert.equal(normalizeDirection(valid), valid, valid);
  }
  for (const invalid of ["", "bad", "auto-auto", "zh-xx", "xx-en", "zh-en-ja", null, 123]) {
    assert.equal(isValidDirection(invalid), false, String(invalid));
    assert.equal(normalizeDirection(invalid), "auto", String(invalid));
  }
  assert.equal(normalizeTranslationSettings({ direction: "ja-zh" }).direction, "ja-zh");
  assert.equal(normalizeTranslationSettings({ direction: "auto-fr" }).direction, "auto-fr");
  assert.equal(normalizeTranslationSettings({ direction: "bad" }).direction, "auto");
});

test("changing source, target, or swapping produces valid non-redundant directions", () => {
  assert.equal(changeTargetLanguage("auto", "fr"), "auto-fr");
  assert.equal(changeTargetLanguage("auto-fr", "auto"), "auto");
  assert.equal(changeSourceLanguage("auto", "ja"), "ja-zh");
  assert.equal(changeSourceLanguage("auto", "zh"), "zh-en");
  assert.equal(changeSourceLanguage("auto-fr", "ja"), "ja-fr");
  assert.equal(changeSourceLanguage("en-ja", "ja"), "ja-en");
  assert.equal(changeTargetLanguage("ja-zh", "ja"), "zh-ja");
  assert.equal(changeSourceLanguage("ja-zh", "auto"), "auto-zh");
  assert.equal(formatDirection("ja", "auto"), "ja-zh");
  assert.equal(swapDirection("auto"), null);
  assert.equal(swapDirection("auto-fr"), null);
  assert.equal(swapDirection("zh-en"), "en-zh");
  assert.equal(swapDirection("ja-zh"), "zh-ja");
});

test("translation panel draft persists in memory until reset and reports content accurately", () => {
  resetPanelDraft();
  assert.equal(hasTranslationContent(getPanelDraft()), false);
  let notifications = 0;
  const unsubscribe = subscribePanelDraft(() => { notifications += 1; });
  try {
    updatePanelDraft({ input: "こんにちは", output: "你好" });
    assert.equal(notifications, 1);
    assert.equal(getPanelDraft().input, "こんにちは");
    assert.equal(getPanelDraft().output, "你好");
    assert.equal(hasTranslationContent(getPanelDraft()), true);

    updatePanelDraft({ input: "  " });
    assert.equal(hasTranslationContent(getPanelDraft()), true);

    resetPanelDraft();
    assert.equal(getPanelDraft().input, "");
    assert.equal(getPanelDraft().output, "");
    assert.equal(hasTranslationContent(getPanelDraft()), false);
  } finally {
    unsubscribe();
    resetPanelDraft();
  }
});
