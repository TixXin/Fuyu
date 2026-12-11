import * as esbuild from "esbuild";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { defineService, isServiceDefinition } from "@fuyu/plugin-base/services";
import { createTestHost } from "@fuyu/plugin-base/testing";
import { resolveServicesFallback } from "../bundle.mjs";
import { build } from "../build.mjs";
import { BuildError } from "../errors.mjs";
import { findSample } from "../shots/bundle.mjs";

export const HOST_OUT_DIR = join("build", "preview-host");
const CLOCK_STEP_MS = 100;
const SERVICES = /^(?:@fuyu\/plugin-services|fuyu-plugin\/services|@fuyu\/plugin-base\/services)$/;
const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const list = (value) => (Array.isArray(value) ? value : []);

async function loadSample(root, sample, outDir) {
  const entry = `${sample ? `export { default as sample } from ${JSON.stringify(sample)};\n` : "export const sample = null;\n"}export * as services from "fuyu-plugin/services";\n`;
  let result;
  try {
    result = await esbuild.build({
      absWorkingDir: root,
      stdin: { contents: entry, resolveDir: root, sourcefile: "fuyu-preview-host.js", loader: "js" },
      bundle: true,
      platform: "node",
      format: "esm",
      target: "node22",
      write: false,
      logLevel: "silent",
      plugins: [{ name: "fuyu-preview-host", setup: (b) => b.onResolve({ filter: SERVICES }, (args) => resolveServicesFallback(root, args.path)) }],
    });
  } catch (error) {
    if (Array.isArray(error?.errors)) throw new BuildError("the sample data failed to build for the host", error.errors.map((message) => ({ file: message.location?.file, line: message.location?.line, message: message.text, code: "esbuild" })));
    throw error;
  }
  const file = join(outDir, `sample-${Date.now()}.mjs`);
  writeFileSync(file, result.outputFiles[0].text);
  const loaded = await import(pathToFileURL(file).href);
  const known = new Map(Object.values(loaded.services ?? {}).filter(isServiceDefinition).map((definition) => [definition.name, definition]));
  return { sample: isObject(loaded.sample) ? loaded.sample : null, known };
}

function definitionFor(name, entry, known) {
  if (known.has(name)) return known.get(name);
  const methods = Object.fromEntries(Object.keys(isObject(entry?.calls) ? entry.calls : {}).map((method) => [method, true]));
  const events = Object.fromEntries(list(entry?.events).map((event) => [String(event?.event), true]));
  return defineService(name, { methods, events });
}

export function sampleFakes(sample, known, demo) {
  const services = isObject(sample?.services) ? sample.services : {};
  return Object.entries(services).map(([name, entry]) => {
    const definition = definitionFor(name, entry, known);
    const calls = isObject(entry?.calls) ? entry.calls : {};
    const impl = {};
    for (const method of Object.keys(definition.methods)) {
      if (!Object.hasOwn(calls, method)) continue;
      const answer = calls[method];
      impl[method] = (params) => (typeof answer === "function" ? answer(params, demo) : answer);
    }
    return { name, definition, impl, events: list(entry?.events) };
  });
}

export async function startPreviewHost(dir, { onLog, onStatus } = {}) {
  const outDir = join(dir, HOST_OUT_DIR);
  mkdirSync(outDir, { recursive: true });
  const built = await build(dir, { outDir: join(outDir, "package") });
  const { sample, known } = await loadSample(dir, findSample(dir), outDir);
  const timers = new Set();
  const providers = new Map();
  const demo = {
    publish: () => {},
    serviceEvent(service, event, data) {
      try {
        providers.get(service)?.emit(event, data ?? null);
      } catch {}
    },
    every(ms, run) {
      const id = setInterval(run, Math.max(50, Number(ms) || 1000));
      timers.add(id);
      return () => {
        clearInterval(id);
        timers.delete(id);
      };
    },
  };
  const fakes = sampleFakes(sample, known, demo);
  const start = sample?.now !== undefined && sample?.now !== null ? new Date(sample.now).getTime() : Date.now();
  const host = await createTestHost({
    plugin: built.outDir,
    now: Number.isNaN(start) ? Date.now() : start,
    fetch: (request) => fetch(request),
  });
  for (const fake of fakes) providers.set(fake.name, host.provide(fake.definition, fake.impl));
  await host.idle().catch(() => {});
  for (const fake of fakes) for (const event of fake.events) demo.serviceEvent(fake.name, event?.event, event?.data);
  await host.idle().catch(() => {});
  const listeners = new Set();
  const offMessages = host.ctx.clients.onMessage((message) => {
    if (message.plugin !== host.id) return;
    const data = JSON.parse(JSON.stringify(message.data ?? null));
    for (const listener of listeners) listener({ topic: message.topic, data });
  });
  let seen = 0;
  const report = () => {
    for (const entry of host.logs.slice(seen)) onLog?.(entry);
    seen = host.logs.length;
    onStatus?.(host.status());
  };
  let last = Date.now();
  const clock = setInterval(() => {
    const now = Date.now();
    void host.clock.advance(now - last).catch(() => {});
    last = now;
    report();
  }, CLOCK_STEP_MS);
  report();
  return {
    id: host.id,
    host,
    warnings: built.warnings ?? [],
    status: () => host.status(),
    async call(window, method, params) {
      return host.call(method, params, { window: typeof window === "string" && window ? window : "island" });
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    async stop() {
      clearInterval(clock);
      for (const id of timers) clearInterval(id);
      if (typeof offMessages === "function") offMessages();
      listeners.clear();
      await host.stop();
    },
  };
}
