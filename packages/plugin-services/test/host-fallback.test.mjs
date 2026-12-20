import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { build } from "../../plugin-cli/src/index.mjs";

const REPO_ROOT = fileURLToPath(new URL("../../..", import.meta.url));
const SERVICES_ENTRY = pathToFileURL(join(REPO_ROOT, "packages/plugin-services/src/index.mjs")).href;
const SERVICES_HUB = pathToFileURL(join(REPO_ROOT, "packages/plugin-base/src/host/services.mjs")).href;
const CLIENT_SERVICES = pathToFileURL(join(REPO_ROOT, "packages/plugin-base/src/client/services.mjs")).href;

const scratch = mkdtempSync(join(tmpdir(), "fuyu-services-fallback-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const V0311_HOST_SERVICES = `
export const SERVICE_NAME = /^[a-z][a-z0-9-]*(?:\\.[a-z][a-z0-9-]*)*\\/v[1-9]\\d*$/;
export const MEMBER_NAME = /^[a-z][A-Za-z0-9]{0,63}$/;
export const RESERVED_MEMBERS = Object.freeze(["on", "then", "catch", "finally", "constructor", "toJSON", "toString", "valueOf"]);
export const DEFAULT_TIMEOUT_MS = 30000;
export function defineService(name, { methods = {}, events = {} } = {}) {
  const at = name.lastIndexOf("/v");
  return Object.freeze({ name, base: name.slice(0, at), version: Number(name.slice(at + 2)), methods: Object.freeze(methods), events: Object.freeze(events) });
}
export function isServiceDefinition(value) {
  return Boolean(value && typeof value === "object" && typeof value.name === "string" && SERVICE_NAME.test(value.name) && value.methods && typeof value.methods === "object" && value.events && typeof value.events === "object");
}
export const commandsV1 = defineService("commands/v1", { methods: { list: true, run: true }, events: { changed: true } });
export const pluginConfigV1 = defineService("plugin-config/v1", { methods: { list: true, get: true, set: true, reset: true }, events: { changed: true } });
export const pluginWindowsV1 = defineService("plugin-windows/v1", { methods: { getRules: true, setRules: true, list: true }, events: { changed: true } });
`;

function runWithStubHost(stubSource, script) {
  const dir = mkdtempSync(join(scratch, "run-"));
  const stubFile = join(dir, "old-host-services.mjs");
  const loaderFile = join(dir, "loader.mjs");
  const runnerFile = join(dir, "runner.mjs");
  writeFileSync(stubFile, stubSource);
  writeFileSync(
    loaderFile,
    `import { registerHooks } from "node:module";
const target = ${JSON.stringify(pathToFileURL(stubFile).href)};
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "@fuyu/plugin-base/services") return { url: target, shortCircuit: true };
    return nextResolve(specifier, context);
  },
});
`,
  );
  writeFileSync(runnerFile, script);
  return spawnSync(process.execPath, ["--import", pathToFileURL(loaderFile).href, runnerFile], { encoding: "utf8" });
}

test("plugin-services loads on a 0.3.11 host lacking newer exports and throws clear version errors when calling fallback services", () => {
  const res = runWithStubHost(
    V0311_HOST_SERVICES,
    `import assert from "node:assert/strict";
import * as services from ${JSON.stringify(SERVICES_ENTRY)};
import { Services } from ${JSON.stringify(SERVICES_HUB)};
import { createServiceProxy } from ${JSON.stringify(CLIENT_SERVICES)};

assert.equal(services.biometricsV1.name, "biometrics/v1");
assert.equal(services.pluginStorageV1.name, "plugin-storage/v1");
assert.equal(services.accountsV1.name, "accounts/v1");
assert.equal(services.secretsV1.name, "secrets/v1");
assert.equal(services.BIOMETRICS_TIMEOUT_SECONDS, 60);
assert.equal(services.SIGN_IN_TIMEOUT_SECONDS, 300);
assert.equal(services.REFRESH_BEFORE_SECONDS, 120);
assert.ok(Array.isArray(services.EXPERIMENTAL_SERVICES));
assert.ok(services.SERVICES.includes("biometrics/v1"));
assert.ok(services.SERVICES.includes("plugin-storage/v1"));
assert.deepEqual([...services.COMMAND_VIEW_TYPES], ["list", "grid", "detail", "form"]);

const hub = new Services();
const proxy = createServiceProxy(async () => null);
const checks = [
  [services.biometricsV1, "0.3.18-beta.4"],
  [services.pluginStorageV1, "0.3.17"],
  [services.accountsV1, "0.3.16-beta.1"],
  [services.secretsV1, "0.3.12-beta.2"],
];
for (const [def, version] of checks) {
  assert.throws(
    () => hub.get({}, def),
    (error) => error.code === "unsupported" && error.message.includes(version) && error.message.includes("需要浮屿"),
    def.name + " on host",
  );
  assert.throws(
    () => proxy.get(def),
    (error) => error.code === "unsupported" && error.message.includes(version) && error.message.includes("需要浮屿"),
    def.name + " in window",
  );
}
console.log("OK");
`,
  );
  assert.equal(res.status, 0, `${res.stdout}\n${res.stderr}`);
  assert.equal(res.stdout.trim(), "OK");
});

test("bundled official alarm and countdown host modules load without SyntaxError on a 0.3.11 host", async () => {
  for (const slug of ["alarm", "countdown"]) {
    const outDir = join(scratch, `built-${slug}`);
    const built = await build(join(REPO_ROOT, "plugins/v3/official", slug), { official: true, outDir });
    const hostPath = join(built.outDir, "dist/host.js");
    const hostCode = readFileSync(hostPath, "utf8");
    assert.doesNotMatch(hostCode, /import\s*\{[^}]*\b(?:biometricsV1|pluginStorageV1|accountsV1|secretsV1)\b[^}]*\}\s*from\s*["']@fuyu\/plugin-base\/services["']/, slug);
    const res = runWithStubHost(
      V0311_HOST_SERVICES,
      `import * as mod from ${JSON.stringify(pathToFileURL(hostPath).href)};
if (typeof mod.apply !== "function") throw new Error("missing apply");
console.log(mod.name);
`,
    );
    assert.equal(res.status, 0, `${slug}: ${res.stdout}\n${res.stderr}`);
    assert.equal(res.stdout.trim(), `@fuyu/${slug}`);
  }
});
