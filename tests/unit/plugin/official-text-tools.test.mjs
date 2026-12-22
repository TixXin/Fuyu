import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { apply as applyCalculator } from "../../../plugins/v3/official/calculator/src/host.ts";
import * as calculatorModel from "../../../plugins/v3/official/calculator/src/model.ts";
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
