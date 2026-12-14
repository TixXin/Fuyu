import assert from "node:assert/strict";
import test from "node:test";
import { DIAGNOSIS } from "@fuyu/plugin-base/diagnosis";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/settings/pluginDiagnosis.ts";
import { marketProvidersOf, normalizeDiagnosis, problemText } from "../../../src/desktop/ui/windows/settings/pluginDiagnosis.ts";

const placeholders = (...texts) => new Set(texts.flatMap((text) => [...text.matchAll(/\{([a-zA-Z]+)\}/g)].map((match) => match[1])));

test("the settings page explains every code the host reports, in both languages, with only the values the host fills in", () => {
  for (const texts of [zhCN, en]) {
    assert.deepEqual(Object.keys(texts.codes).sort(), Object.keys(DIAGNOSIS).sort());
    for (const [code, { message, fix }] of Object.entries(texts.codes)) {
      const filled = placeholders(DIAGNOSIS[code].en.message, DIAGNOSIS[code].en.fix);
      for (const name of placeholders(message, fix)) assert.ok(filled.has(name), `${code} uses {${name}}, which the host does not send`);
    }
  }
});

test("a diagnosis from the host is read defensively: unknown codes and broken rows are dropped, levels come from the code", () => {
  const read = normalizeDiagnosis({
    id: "@ann/widget",
    state: "waiting",
    problems: [{ code: "service-provider-off", level: "info", service: "ann.maps/v1", provider: "@ann/maps" }, { code: "toString" }, { code: "made-up" }, null],
    uses: [{ service: "ann.maps/v1", required: true, provider: "@ann/maps", ready: false }, { nothing: true }],
    usedBy: [{ plugin: "@ann/far", service: "ann.widget/v1" }, { service: "x" }],
  });
  assert.deepEqual(read?.problems.map((problem) => [problem.code, problem.level]), [["service-provider-off", "error"]]);
  assert.equal(read?.uses.length, 1);
  assert.deepEqual(read?.usedBy, [{ plugin: "@ann/far", service: "ann.widget/v1", required: true, range: undefined }]);
  assert.equal(normalizeDiagnosis({ id: 1 }), null);
  assert.deepEqual(problemText(zhCN, read.problems[0]), { message: "在等服务 ann.maps/v1：提供它的 @ann/maps 已停用。", fix: "打开 @ann/maps。" });
  const restricted = normalizeDiagnosis({
    id: "@ann/hand",
    state: "waiting",
    problems: [
      { code: "service-restricted", level: "error", service: "approvals/v1" },
      { code: "service-out-of-reach", level: "error", service: "extensions" },
    ],
    uses: [],
    usedBy: [],
  });
  assert.match(problemText(zhCN, restricted.problems[0]).message, /approvals\/v1.*受限运行/);
  assert.match(problemText(en, restricted.problems[1]).message, /extensions.*isolated process/);
});

test("a service no installed plugin provides is looked up in the market catalog", () => {
  const candidate = (provides) => ({ confirmation: { provides } });
  const snapshot = {
    installed: [],
    plugins: [
      { name: "@bob/calendar", install: null, manual: candidate(["bob.calendar/v1"]), autoUpdate: null },
      { name: "@bob/other", install: candidate(["bob.other/v1"]), manual: null, autoUpdate: null },
    ],
  };
  const missing = { code: "service-missing", level: "error", service: "bob.calendar/v1", scope: "bob" };
  assert.deepEqual(marketProvidersOf(snapshot, missing), ["@bob/calendar"]);
  assert.deepEqual(marketProvidersOf(snapshot, { ...missing, service: "bob.none/v1" }), [], "an empty list says the market has none either");
  assert.equal(marketProvidersOf(null, missing), null, "without a catalog nothing is claimed");
  assert.equal(marketProvidersOf(snapshot, { code: "service-provider-off", level: "error", service: "bob.calendar/v1" }), null);
});
