import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { RUST_METHODS, captureV1, dragV1, ocrV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { normalizeCaptureParams, provideCaptureService } from "../../../src/desktop/ui/features/plugin-kernel/host/captureHost.mjs";
import { normalizeDragPaths, provideDragService } from "../../../src/desktop/ui/features/plugin-kernel/host/dragHost.mjs";
import { normalizeOcrInput, provideOcrService } from "../../../src/desktop/ui/features/plugin-kernel/host/ocrHost.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function makeEntry(id, { permissions = [], tier = "main" } = {}) {
  return { fork: {}, options: { id, [SOURCE]: { source: "market", declared: { permissions } }, ...(tier === "restricted" ? { [TIER]: "restricted" } : {}) } };
}

function createFakeProviders(handlers) {
  const calls = [];
  const provided = {};
  const entries = [
    makeEntry("@demo/full", { permissions: ["capture:screen", "ocr:read", "drag:files"] }),
    makeEntry("@demo/none"),
    makeEntry("@demo/manual", { permissions: ["capture:screen", "ocr:read", "drag:files"], tier: "restricted" }),
  ];
  const ctx = {
    loader: { entries: () => entries },
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        return handlers[method](params);
      },
    },
    services: { provide: (def, impl) => ((provided[def.name] = impl), {}) },
  };
  provideCaptureService(ctx);
  provideOcrService(ctx);
  provideDragService(ctx);
  return { provided, calls };
}

test("capture/v1, ocr/v1 and drag/v1 enforce permissions, restricted host isolation, and parameter validation", async () => {
  const { provided, calls } = createFakeProviders({
    "capture.permissions": () => ({ granted: true, osReady: true }),
    "capture.displays": () => ({ displays: [{ id: "0:1920x1080@0,0", name: "Main", x: 0, y: 0, width: 1920, height: 1080, scaleFactor: 2, primary: true }] }),
    "capture.targets": () => ({ targets: [{ id: 1, x: 10, y: 20, width: 800, height: 600 }] }),
    "capture.capture": () => ({ dataUrl: "data:image/png;base64,AA==", mime: "image/png", width: 800, height: 600, bytes: 2 }),
    "ocr.recognize": () => ({ text: "Hello", blocks: [{ text: "Hello", x: 1, y: 2, width: 30, height: 12 }] }),
    "ocr.readQr": () => ({ texts: ["https://fuyu.tix.xin"], codes: [{ text: "https://fuyu.tix.xin", x: 0, y: 0, width: 64, height: 64 }] }),
    "drag.permissions": () => ({ granted: true }),
    "drag.start": () => ({ dropped: true }),
  });

  const capture = provided["capture/v1"];
  const ocr = provided["ocr/v1"];
  const drag = provided["drag/v1"];

  assert.deepEqual(await capture.permissions(null, { plugin: "@demo/full" }), { declared: true, granted: true, osReady: true });
  assert.deepEqual(await capture.permissions(null, { plugin: "@demo/manual" }), { declared: true, granted: false, osReady: true });
  assert.equal((await capture.displays(null, { plugin: "@demo/full" })).displays.length, 1);
  assert.equal((await capture.targets(null, { plugin: "@demo/full" })).targets.length, 1);
  assert.equal((await capture.capture({ rect: { x: 0, y: 0, width: 100, height: 100 }, maxWidth: 800, format: "png" }, { plugin: "@demo/full" })).mime, "image/png");
  await assert.rejects(() => capture.displays(null, { plugin: "@demo/none" }), { code: "permission-undeclared" });
  await assert.rejects(() => capture.capture({}, { plugin: "@demo/manual" }), { code: "forbidden" });
  await assert.rejects(() => capture.capture({}, { plugin: "@demo/full", window: "island" }), { code: "forbidden" });

  assert.equal((await ocr.recognize({ imageDataUrl: "data:image/png;base64,AA==" }, { plugin: "@demo/full" })).text, "Hello");
  assert.deepEqual((await ocr.readQr({ path: "/tmp/code.png" }, { plugin: "@demo/full" })).texts, ["https://fuyu.tix.xin"]);
  assert.equal((await ocr.recognize({ imageDataUrl: "data:image/png;base64,AA==" }, { plugin: "@demo/manual", window: "peer" })).text, "Hello");
  await assert.rejects(() => ocr.recognize({ path: "/tmp/secret.png" }, { plugin: "@demo/manual", window: "peer" }), { code: "forbidden" });
  await assert.rejects(() => ocr.recognize({ imageDataUrl: "data:image/png;base64,AA==" }, { plugin: "@demo/none" }), { code: "permission-undeclared" });
  await assert.rejects(() => ocr.recognize({ imageDataUrl: "data:image/png;base64,AA==" }, { plugin: "@demo/full", window: "island" }), { code: "forbidden" });

  assert.deepEqual(await drag.permissions(null, { plugin: "@demo/full" }), { declared: true, granted: true });
  assert.deepEqual(await drag.start({ paths: ["/tmp/a.png"] }, { plugin: "@demo/full" }), { dropped: true });
  await assert.rejects(() => drag.start({ paths: ["/tmp/a.png"] }, { plugin: "@demo/none" }), { code: "permission-undeclared" });
  await assert.rejects(() => drag.start({ paths: ["/tmp/a.png"] }, { plugin: "@demo/manual" }), { code: "forbidden" });
  await assert.rejects(() => drag.start({ paths: ["/tmp/a.png"] }, { plugin: "@demo/full", window: "island" }), { code: "forbidden" });
  assert.equal(calls.filter((call) => call.method === "drag.start").length, 1);

  assert.throws(() => normalizeCaptureParams({ maxWidth: 10 }), { code: "bad-params" });
  assert.throws(() => normalizeCaptureParams({ rect: { x: 0, y: 0, width: 0, height: 10 } }), { code: "bad-params" });
  assert.throws(() => normalizeCaptureParams({ format: "bmp" }), { code: "bad-params" });
  assert.throws(() => normalizeOcrInput({}, "recognize"), { code: "bad-params" });
  assert.throws(() => normalizeOcrInput({ imageDataUrl: "data:image/png;base64,AA==", path: "/tmp/a.png" }, "recognize"), { code: "bad-params" });
  assert.throws(() => normalizeDragPaths({ paths: [] }), { code: "bad-params" });
});

test("device-events builtin mounts capture/v1, ocr/v1 and drag/v1 even when screenshot and file-shelf are disabled", async () => {
  const dir = mkdtempSync(join(tmpdir(), "primitives-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "- id: screenshot\n  disabled: true\n- id: file-shelf\n  disabled: true\n");
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.id !== undefined) write({ id: message.id, result: {} });
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  const host = await startHost({ dir, builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  const names = host.services().map((service) => service.name);
  assert.ok(names.includes(captureV1.name));
  assert.ok(names.includes(ocrV1.name));
  assert.ok(names.includes(dragV1.name));
  for (const method of ["capture.permissions", "capture.displays", "capture.targets", "capture.capture", "ocr.recognize", "ocr.readQr", "drag.permissions", "drag.start"]) {
    assert.ok(RUST_METHODS.includes(method), method);
  }
});
