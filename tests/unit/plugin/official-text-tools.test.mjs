import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { toRmbUpper } from "../../../plugins/v3/official/calculator/src/chinese.ts";
import { tryEvaluate } from "../../../plugins/v3/official/calculator/src/expr.ts";
import { formatMoney, formatNumber } from "../../../plugins/v3/official/calculator/src/format.ts";
import { apply as applyCalculator } from "../../../plugins/v3/official/calculator/src/host.ts";
import * as calculatorModel from "../../../plugins/v3/official/calculator/src/model.ts";
import { parseQuery, resolveUnit } from "../../../plugins/v3/official/calculator/src/query.ts";
import { loadDefaultEcdictEngine } from "../../../plugins/v3/official/ecdict/src/dictionary.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

test("calculator: typing on a page opened by the Open on setting stays on that page", async (t) => {
  const dataDir = mkdtempSync(join(tmpdir(), "fuyu-calculator-"));
  t.after(() => rmSync(dataDir, { recursive: true, force: true }));
  writeFileSync(join(dataDir, "prefs.json"), JSON.stringify({ tab: "calc", settings: { openOn: "currency" } }));
  const host = runOfficialHost(t, applyCalculator, { dataDir, extras: { effect: () => {} } });
  const opened = await host.call("calculator.prefs");
  assert.equal(opened.tab, "currency");
  const saving = host.call("calculator.setPrefs", { fields: { "currency.amount": "1" } });
  await host.advance(500);
  const saved = await saving;
  const shown = calculatorModel.adoptSaved(opened, saved);
  assert.equal(shown.tab, "currency");
  assert.equal(shown.fields["currency.amount"], "1");
});

test("calculator: whole numbers keep every digit and small results keep their precision", () => {
  assert.equal(formatNumber(12_345_678_901), "12,345,678,901");
  assert.equal(formatNumber(123_456_789_012_345, 6), "123,456,789,012,345");
  assert.equal(formatNumber(12_345_678.9, 6), "12,345,679");
  assert.equal(formatNumber(0.000123456789), "0.000123456789");
  assert.equal(formatNumber(1.23456e-8), "0.0000000123456");
  assert.equal(formatNumber(1 / 3), "0.3333333333");
  assert.equal(formatMoney(1e21), "1e21");
});

test("calculator: everyday unit words mean the everyday unit", () => {
  const unit = (word) => {
    const target = resolveUnit(word);
    return `${target?.category}:${target?.id}`;
  };
  assert.equal(unit("seconds"), "time:s");
  assert.equal(unit("second"), "time:s");
  assert.equal(unit("hours"), "time:h");
  assert.equal(unit("hour"), "time:h");
  assert.equal(unit("ounces"), "weight:oz");
  assert.equal(unit("metres"), "length:m");
  assert.equal(unit("miles"), "length:mi");
  assert.equal(unit("feet"), "length:ft");
  assert.equal(parseQuery("90 seconds to minutes")?.to.id, "min");
});

test("calculator: roots, thousands separators and x multiply where people write them", () => {
  assert.equal(tryEvaluate("√9"), 3);
  assert.equal(tryEvaluate("2√9+1"), 7);
  assert.equal(tryEvaluate("√(16)"), 4);
  assert.equal(tryEvaluate("1,234+1"), 1235);
  assert.equal(tryEvaluate("1,234,567.5*2"), 2_469_135);
  assert.equal(tryEvaluate("max(1,234)"), 234);
  assert.equal(tryEvaluate("max((1,234),5)"), 1234);
  assert.equal(parseQuery("1,234 km to m")?.value, 1234);
  assert.equal(tryEvaluate("(1+2)x3"), 9);
  assert.equal(tryEvaluate("50% x 4"), 2);
  assert.equal(tryEvaluate("ans x 2", { ans: 21 }), 42);
  assert.equal(tryEvaluate("3 x sqrt(4)"), 6);
  assert.equal(tryEvaluate("exp(0)"), 1);
});

test("calculator: mistyped numbers are an error and rounding noise is gone", () => {
  assert.equal(tryEvaluate("1.2.3"), null);
  assert.equal(tryEvaluate("1 000 + 1"), null);
  assert.equal(tryEvaluate("sin(180)"), 0);
  assert.equal(tryEvaluate("cos(90)"), 0);
  assert.equal(tryEvaluate("tan(180)"), 0);
  assert.equal(tryEvaluate("0.1+0.2-0.3"), 0);
  assert.equal(tryEvaluate("1e-20+1e-21") > 0, true);
});

test("calculator: RMB in words rounds half a fen up and never says minus zero", () => {
  assert.equal(toRmbUpper("0.285"), "贰角玖分");
  assert.equal(toRmbUpper("1.005"), "壹元零壹分");
  assert.equal(toRmbUpper("9.995"), "壹拾元整");
  assert.equal(toRmbUpper("-0.001"), "零元整");
  assert.equal(toRmbUpper("-0.01"), "负壹分");
});

test("calculator: a history entry gives back its whole expression", () => {
  assert.equal(calculatorModel.historyExpr("5 km = mi = 3.106855961 Mile"), "5 km = mi");
  assert.equal(calculatorModel.historyExpr("1+2 = 3"), "1+2");
});

test("dictionary: inflected words lead to their own base word", () => {
  const engine = loadDefaultEcdictEngine();
  const lemma = (word) => /原形：([a-z]+)/.exec(engine.translate(word))?.[1];
  const expected = {
    using: "use", died: "die", hoped: "hope", hoping: "hope", cared: "care", breathed: "breathe", cuter: "cute",
    stopped: "stop", called: "call", wanted: "want", carrying: "carry", studied: "study", tied: "tie",
    aided: "aid", suiting: "suit", darker: "dark", bigger: "big", happier: "happy",
  };
  for (const [word, base] of Object.entries(expected)) assert.equal(lemma(word), base, word);
});

test("dictionary: a curly apostrophe finds the same entry as a straight one", () => {
  const engine = loadDefaultEcdictEngine();
  assert.equal(engine.translate("don’t"), engine.translate("don't"));
  assert.doesNotMatch(engine.translate("don’t"), /未在离线词典中找到/);
});
