import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { fill } from "../../../src/mobile/src/i18n/format.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { planSummary, spokenStep } from "../../../src/mobile/src/ui/session/planSummary.ts";

const tr = (table) => (key, values) => fill(table[key], values);
const view = (extra) => ({ mode: "running", known: true, position: 3, total: 7, done: 2, currentText: "写解析器", moreActive: 0, rows: [], hiddenRows: 0, uncertain: false, partial: false, ...extra });

test("the collapsed line reads right in both languages for each mode", () => {
  assert.equal(planSummary(view({}), tr(zh)), "3/7 · 写解析器");
  assert.equal(planSummary(view({}), tr(en)), "3/7 · 写解析器");
  assert.equal(planSummary(view({ moreActive: 1, currentText: "x" }), tr(zh)), "3/7 · x 等 1 项");
  assert.equal(planSummary(view({ moreActive: 1, currentText: "x" }), tr(en)), "3/7 · x and 1 more");
  assert.equal(planSummary(view({ known: false, currentText: null }), tr(zh)), "第 3/7 步");
  assert.equal(planSummary(view({ known: false, currentText: null }), tr(en)), "Step 3 of 7");
  assert.equal(planSummary(view({ mode: "stopped" }), tr(zh)), "停在第 3/7 步");
  assert.equal(planSummary(view({ mode: "stopped" }), tr(en)), "Stopped at step 3 of 7");
  assert.equal(planSummary(view({ mode: "done", position: 7 }), tr(zh)), "7 步全部完成");
  assert.equal(planSummary(view({ mode: "done", position: 1, total: 1 }), tr(en)), "All steps done (1)");
});

test("every step is read with its state, and an empty step is read by its number", () => {
  assert.equal(spokenStep("done", "a", 0, tr(zh)), "已完成：a");
  assert.equal(spokenStep("active", "a", 0, tr(en)), "In progress: a");
  assert.equal(spokenStep("blocked", "", 4, tr(zh)), "受阻：第 5 步");
  assert.equal(spokenStep("skipped", "", 1, tr(en)), "Skipped: Step 2");
});

test("the plan texts exist in both languages with the same placeholders", () => {
  const keys = Object.keys(zh).filter((key) => key.startsWith("plan"));
  assert.ok(keys.length > 15);
  for (const key of keys) {
    const names = (text) => (text.match(/\{\w+\}/g) ?? []).sort().join(",");
    assert.ok(en[key], key);
    assert.equal(names(en[key]), names(zh[key]), key);
  }
});
