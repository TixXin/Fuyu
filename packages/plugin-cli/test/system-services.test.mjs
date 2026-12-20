import assert from "node:assert/strict";
import { test } from "node:test";
import { checkSystemServices, SYSTEM_SERVICE_NAMES } from "../src/systemServices.mjs";

const run = (sources, { inject = [], permissions = [], replaces } = {}) => {
  const result = checkSystemServices({ app: { replaces }, appKey: "fuyu", inject, permissions, sources });
  return { errors: result.errors.map((issue) => issue.code), warnings: result.warnings.map((issue) => issue.code) };
};

test("code that uses selection/v1 or notifications/v1 needs it injected and its permission declared", () => {
  assert.deepEqual(run("ctx.services.get(selectionV1).get()"), { errors: ["selection-inject", "selection-permission"], warnings: [] });
  assert.deepEqual(run('ctx.services.get("notifications/v1")', { inject: ["notifications/v1"], permissions: ["notifications:show"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("", { inject: ["selection/v1"] }), { errors: ["selection-permission"], warnings: [] });
});

test("moving windows through windows.manage/v1 asks for windows:write on top of windows:read", () => {
  const sources = "const w = ctx.services.get(windowsManageV1); await w.snap({ id, layout: 'left-half' });";
  assert.deepEqual(run(sources, { inject: ["windows.manage/v1"], permissions: ["windows:read"] }), { errors: [], warnings: ["windows-manage-write-permission"] });
  assert.deepEqual(run(sources, { inject: ["windows.manage/v1"], permissions: ["windows:read", "windows:write"] }), { errors: [], warnings: [] });
});

test("no third-party plugin may replace the new system services", () => {
  assert.deepEqual(SYSTEM_SERVICE_NAMES, ["selection/v1", "windows.manage/v1", "notifications/v1", "capture/v1", "ocr/v1", "drag/v1", "biometrics/v1", "agents.transcript/v1"]);
  assert.deepEqual(run("", { replaces: ["windows.manage/v1", "capture/v1", "ocr/v1", "drag/v1", "biometrics/v1", "weather/v1"] }).errors, [
    "non-replaceable",
    "non-replaceable",
    "non-replaceable",
    "non-replaceable",
    "non-replaceable",
  ]);
});

test("capture/v1, ocr/v1, drag/v1 and biometrics/v1 require injection and permission declaration", () => {
  assert.deepEqual(run("ctx.services.get(captureV1).displays()"), { errors: ["capture-inject", "capture-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(captureV1).displays()", { inject: ["capture/v1"], permissions: ["capture:screen"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(ocrV1).recognize({ path })"), { errors: ["ocr-inject", "ocr-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(ocrV1).recognize({ path })", { inject: ["ocr/v1"], permissions: ["ocr:read"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(dragV1).start({ paths })"), { errors: ["drag-inject", "drag-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(dragV1).start({ paths })", { inject: ["drag/v1"], permissions: ["drag:files"] }), { errors: [], warnings: [] });
  assert.deepEqual(run("ctx.services.get(biometricsV1).authenticate({ reason: 'Unlock' })"), { errors: ["biometrics-inject", "biometrics-permission"], warnings: [] });
  assert.deepEqual(run("", { inject: ["biometrics/v1"] }), { errors: ["biometrics-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(biometricsV1).authenticate({ reason: 'Unlock' })", { inject: ["biometrics/v1"], permissions: ["biometrics:authenticate"] }), { errors: [], warnings: [] });
});

test("reading AI conversations through agents.transcript/v1 requires agents:transcript", () => {
  assert.deepEqual(run("ctx.services.get(agentsTranscriptV1).tail({ provider, sessionId })"), { errors: ["agents-transcript-inject", "agents-transcript-permission"], warnings: [] });
  assert.deepEqual(run("", { inject: ["agents.transcript/v1"] }), { errors: ["agents-transcript-permission"], warnings: [] });
  assert.deepEqual(run("ctx.services.get(agentsTranscriptV1).tail({ provider, sessionId })", { inject: ["agents.transcript/v1"], permissions: ["agents:transcript"] }), { errors: [], warnings: [] });
});

test("aboveFullscreen in ctx.windows requires windows:above-fullscreen permission", () => {
  const src = "await ctx.windows.create({ id: 'hud', aboveFullscreen: true });";
  assert.deepEqual(run(src), { errors: ["windows-above-fullscreen-permission"], warnings: [] });
  assert.deepEqual(run(src, { permissions: ["windows:above-fullscreen"] }), { errors: [], warnings: [] });
});
