import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { buildContrastAudit, DARK_AUDIT } from "../../../scripts/regression/regression-contrast.mjs";
import {
  buildNarrowClampScript,
  checkPageMatrix,
  MATRIX_DPRS,
  MATRIX_PAGES,
  MATRIX_THEMES,
  MATRIX_WIDTHS,
  matrixVariants,
  OVERFLOW_AUDIT,
  selectMatrixPages,
} from "../../../scripts/regression/matrix.mjs";
import { PAGES, passedChecks, runnerOptions } from "../../../scripts/regression/run-regression.mjs";

test("every listed matrix regression page exists on disk", () => {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
  for (const page of MATRIX_PAGES) {
    assert.ok(existsSync(path.join(root, "tests/regression", page.split("?")[0])), page);
  }
});

test("matrixVariants produces 4 DPRs x 2 widths x 2 themes by default", () => {
  const variants = matrixVariants();
  assert.equal(variants.length, MATRIX_DPRS.length * MATRIX_WIDTHS.length * MATRIX_THEMES.length);
  assert.equal(variants.length, 16);
  assert.equal(variants[0].label, "default@1x/dark");
  assert.equal(variants[variants.length - 1].label, "narrow@1.75x/light");
});

test("runnerOptions parses --matrix and matrix dimension filters", () => {
  const full = runnerOptions(["--matrix"]);
  assert.deepEqual(full.matrix, { dprs: MATRIX_DPRS, widths: MATRIX_WIDTHS, themes: MATRIX_THEMES });
  assert.equal(full.update, false);

  const custom = runnerOptions(["--dpr", "1.25,1.75", "--width", "narrow,420", "--theme", "light", "todo"]);
  assert.deepEqual(custom.words, ["todo"]);
  assert.deepEqual(custom.matrix.dprs, [1.25, 1.75]);
  assert.deepEqual(custom.matrix.widths, [
    { name: "narrow", width: 340, height: 900 },
    { name: "420px", width: 420, height: 900 },
  ]);
  assert.deepEqual(custom.matrix.themes, ["light"]);

  assert.ok(runnerOptions(["--dpr", "0"]).error);
  assert.ok(runnerOptions(["--width", "99"]).error);
  assert.ok(runnerOptions(["--theme", "sepia"]).error);
  assert.equal(runnerOptions(["todo"]).matrix, null);
});

test("selectMatrixPages picks curated pages first and falls back to PAGES for explicit names", () => {
  assert.deepEqual(selectMatrixPages([], PAGES), MATRIX_PAGES);
  assert.deepEqual(selectMatrixPages(["todo"], PAGES), ["todo/todo-island.html"]);
  assert.deepEqual(selectMatrixPages(["window-crash"], PAGES), ["island/window-crash.html"]);
});

test("all injected matrix and contrast audit scripts parse cleanly", () => {
  assert.doesNotThrow(() => new Function(`return ${OVERFLOW_AUDIT}`));
  assert.doesNotThrow(() => new Function(`return ${buildNarrowClampScript(340)}`));
  assert.doesNotThrow(() => new Function(`return ${buildNarrowClampScript(1280)}`));
  assert.doesNotThrow(() => new Function(`return ${DARK_AUDIT}`));
  assert.doesNotThrow(() => new Function(`return ${buildContrastAudit("light", { settleMs: 60 })}`));
});

test("checkPageMatrix sweeps metrics and themes, reports findings, and resets device metrics", async () => {
  const sent = [];
  let overflowCalls = 0;
  const session = {
    errors: [],
    send: async (method, params) => {
      sent.push({ method, params });
      if (method === "Runtime.evaluate" && params.expression === OVERFLOW_AUDIT) {
        overflowCalls += 1;
        if (overflowCalls === 2) {
          return {
            result: {
              value: JSON.stringify([{ key: "div.row", overflowPx: 14, clientWidth: 300, scrollWidth: 314, text: "overflowing" }]),
            },
          };
        }
        return { result: { value: "[]" } };
      }
      if (method === "Runtime.evaluate" && String(params.expression).includes("fuyu-contrast-light")) {
        return { result: { value: "[]" } };
      }
      return { result: { value: "" } };
    },
  };
  const fakeRunPage = async () => ({ outcome: "passed", state: { text: "PASS ok" }, errors: [] });
  const result = await checkPageMatrix({
    session,
    base: "http://127.0.0.1:4173/tests/regression/",
    page: "todo-island.html",
    contrastAllowlist: {},
    matrix: {
      dprs: [1, 1.5],
      widths: [{ name: "narrow", width: 340, height: 900 }],
      themes: ["dark"],
    },
    runPage: fakeRunPage,
    passedChecks,
  });

  assert.equal(result.passed, false);
  assert.equal(result.cells, 2);
  assert.equal(result.failures, 1);
  const metricCalls = sent.filter((c) => c.method === "Emulation.setDeviceMetricsOverride");
  assert.deepEqual(
    metricCalls.map((c) => [c.params.width, c.params.deviceScaleFactor]),
    [[340, 1], [340, 1.5]],
  );
  assert.ok(sent.some((c) => c.method === "Emulation.clearDeviceMetricsOverride"));
  assert.ok(result.lines.some((line) => line.includes("[narrow@1.5x/dark] overflow: 1 element(s)")));
});
