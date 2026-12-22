import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { formatMoney, formatNumber } from "../../../plugins/v3/official/calculator/src/format.ts";
import { apply as applyCalculator } from "../../../plugins/v3/official/calculator/src/host.ts";
import * as calculatorModel from "../../../plugins/v3/official/calculator/src/model.ts";
import { parseQuery, resolveUnit } from "../../../plugins/v3/official/calculator/src/query.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

test("calculator: typing on a page opened by the Open on setting stays on that page", async (t) => {
  const dataDir = mkdtempSync(join(tmpdir(), "fuyu-calculator-"));
  t.after(() => rmSync(dataDir, { recursive: true, force: true }));
  writeFileSync(join(dataDir, "prefs.json"), JSON.stringify({ tab: "calc", settings: { openOn: "currency" } }));
  const host = runOfficialHost(t, applyCalculator, { dataDir });
  const opened = await host.call("calculator.prefs");
  assert.equal(opened.tab, "currency");
  const saved = await host.call("calculator.setPrefs", { fields: { "currency.amount": "1" } });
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
