import assert from "node:assert/strict";
import { test } from "node:test";
import { actionIdOfPath, checkAction, reviewActionText } from "../../../packages/plugin-market/src/actions/index.mjs";
import { httpRequest } from "../../../src/desktop/ui/features/actions/host/http.mjs";
import { inputMatches } from "../../../src/desktop/ui/features/actions/host/match.mjs";
import { runSteps } from "../../../src/desktop/ui/features/actions/host/runner.mjs";
import { createSteps } from "../../../src/desktop/ui/features/actions/host/steps.mjs";
import { MARKET_SAMPLE_NAMES, marketSampleText, officialSample, SAMPLE_KEYS } from "../../../src/desktop/ui/features/actions/settings/officialActions.ts";
import { templateDoc } from "../../../src/desktop/ui/features/actions/settings/templates.ts";

const MARKET_KEYS = SAMPLE_KEYS.filter((key) => key !== "vscode");

test("the ten official samples are the ones the plan names, each in both languages with keywords", () => {
  assert.deepEqual([...SAMPLE_KEYS].sort(), ["base64", "bing-search", "exchange-rate", "github-search", "json-format", "summarize-todo", "timestamp", "translate-copy", "url-codec", "vscode"]);
  for (const key of SAMPLE_KEYS) {
    const doc = officialSample(key);
    for (const field of ["title", "description"]) {
      assert.ok(doc[field]["zh-CN"]?.trim() && doc[field].en?.trim(), `${key} ${field}`);
    }
    assert.ok(Array.isArray(doc.keywords) && doc.keywords.length >= 4, key);
  }
});

test("nine samples pass the market review as they would be filed under actions/fuyu/, and the VS Code one stays out because it runs a program", () => {
  assert.equal(MARKET_KEYS.length, 9);
  for (const key of MARKET_KEYS) {
    const text = marketSampleText(key);
    const path = `actions/fuyu/${MARKET_SAMPLE_NAMES[key]}.fuyu-action.json`;
    const review = reviewActionText(text, { expectedId: actionIdOfPath(path) });
    assert.notEqual(review.tier, "red", `${key}: ${JSON.stringify(review.reasons)}`);
    assert.equal(review.check.warnings.length, 0, key);
    assert.equal(JSON.parse(text).id, `@fuyu/${MARKET_SAMPLE_NAMES[key]}`);
  }
  for (const platform of ["macos", "windows"]) {
    const doc = officialSample("vscode", platform);
    assert.equal(checkAction(doc).ok, true, platform);
    assert.deepEqual(doc.platforms, [platform]);
    const review = reviewActionText(`${JSON.stringify(doc, null, 2)}\n`, { expectedId: doc.id });
    assert.equal(review.tier, "red");
    assert.ok(review.reasons.some((reason) => reason.code === "run"), JSON.stringify(review.reasons));
  }
});

test("starting from a sample in the editor gives a local copy that saves as it is", () => {
  for (const key of SAMPLE_KEYS) {
    for (const platform of ["macos", "windows"]) {
      const doc = templateDoc(key, "zh-CN", undefined, platform);
      assert.match(doc.id, /^local\/[a-z0-9]{8}$/);
      assert.equal(doc.version, undefined);
      assert.equal(doc.engines, undefined);
      const result = checkAction(doc);
      assert.equal(result.ok, true, `${key} ${platform}: ${JSON.stringify(result.errors)}`);
      assert.equal(result.kind, "local");
    }
  }
  assert.equal(templateDoc("vscode", "en", undefined, "macos").steps[0].program, "/usr/bin/open");
  assert.equal(templateDoc("vscode", "en", undefined, "windows").steps[0].program, "rundll32.exe");
});

function harness({ reply } = {}) {
  const opened = [];
  const fetched = [];
  const steps = createSteps({
    services: { clipboard: { copyText: async () => ({ ok: true }) } },
    fetch: async (url) => {
      fetched.push(String(url));
      return new Response(JSON.stringify(reply ?? {}), { headers: { "content-type": "application/json" } });
    },
    http: httpRequest,
    openUrl: async (url) => void opened.push(url),
    runProgram: async () => "",
  });
  const run = async (key, input, params = {}) => {
    const doc = officialSample(key);
    if (doc.accepts.input === "text") assert.equal(inputMatches(doc.accepts, input), true, `${key} should take ${JSON.stringify(input)}`);
    const result = await runSteps({ doc, input, params, steps, signal: new AbortController().signal, deadline: performance.now() + 60_000 });
    assert.equal(result.state, "done", `${key} ${JSON.stringify(input)}: ${JSON.stringify(result.error)}`);
    return result.shown.map((item) => item.text.en).join("\n");
  };
  return { run, opened, fetched };
}

test("the two-way text samples pick the direction from what they are given", async () => {
  const { run } = harness();
  const local = await run("timestamp", "1700000000");
  assert.match(local, /^2023-11-1[45] \d{2}:\d{2}:20$/);
  assert.equal(await run("timestamp", " 1700000000123 "), local);
  assert.equal(await run("timestamp", local), "1700000000");
  assert.equal(await run("timestamp", "2024-01-02T03:04:05Z"), "1704164645");
  assert.equal(await run("base64", "Hello, 浮屿!"), "SGVsbG8sIOa1ruWxvyE=");
  assert.equal(await run("base64", "SGVsbG8sIOa1ruWxvyE="), "Hello, 浮屿!");
  assert.equal(await run("base64", "password"), "cGFzc3dvcmQ=");
  assert.equal(await run("base64", "12345678"), "MTIzNDU2Nzg=");
  assert.equal(await run("url-codec", "a b&c=浮屿"), "a%20b%26c%3D%E6%B5%AE%E5%B1%BF");
  assert.equal(await run("url-codec", "a%20b%26c%3D%E6%B5%AE%E5%B1%BF"), "a b&c=浮屿");
  assert.equal(await run("url-codec", "100%"), "100%25");
  assert.equal(await run("json-format", '{"a":1,"b":[true]}'), '{\n  "a": 1,\n  "b": [\n    true\n  ]\n}');
});

test("the search samples open the site with the text in the address, and the rate sample reads Frankfurter's reply", async () => {
  const { run, opened, fetched } = harness({ reply: { date: "2026-12-01", base: "USD", quote: "CNY", rate: 6.6503 } });
  await run("github-search", "tauri window");
  await run("bing-search", "浮屿");
  assert.deepEqual(opened, ["https://github.com/search?q=tauri%20window", "https://www.bing.com/search?q=%E6%B5%AE%E5%B1%BF"]);
  assert.equal(await run("exchange-rate", "", { from: "USD", to: "CNY" }), "1 USD = 6.6503 CNY (2026-12-01, ECB)");
  assert.deepEqual(fetched, ["https://api.frankfurter.dev/v2/rate/USD/CNY"]);
});
