import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { DIAGNOSIS, explainProblem } from "@fuyu/plugin-base/diagnosis";
import { classifyFailure, startHost } from "@fuyu/plugin-base/host";
import { DEV_LOG_DIAGNOSIS, DEV_LOG_DIR, devLogFile } from "../src/host/dev-log.mjs";
import { serviceError } from "../src/host/services.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup) await step();
});

function manifest(name, app = {}, engines = ">=0.5.0") {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: engines },
    fuyu: { manifest: 1, displayName: { "zh-CN": "示例", en: "Example" }, description: { "zh-CN": "示例插件", en: "An example plugin" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js", ...app },
  });
}

const user = (inject) => `export const name = "user";\nexport const inject = ${JSON.stringify(inject)};\nexport function apply() {}\n`;
const provider = (service, fail = null) => `export const name = "provider";
export function apply(ctx) {
  ${fail ? `throw new Error(${JSON.stringify(fail)});` : ""}
  ctx.services.provide({ name: ${JSON.stringify(service)}, methods: { now: {} }, events: {} }, { now: () => 1 });
}
`;

function installed(id, host, app = {}, engines) {
  return { [`data/packages/${id}/package.json`]: manifest(id, app, engines), [`data/packages/${id}/dist/host.js`]: host };
}

const market = (id, extra = "") => `- id: "${id}"\n  source: market\n${extra}`;

async function open(files, options = {}) {
  const made = workspace(files);
  cleanup.push(made.remove);
  const data = join(made.dir, "data");
  const resolved = typeof options.builtins === "function" ? { ...options, builtins: options.builtins(data) } : options;
  const host = await startHost({ dir: data, appVersion: "0.6.0", ...resolved });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, data };
}

const codes = (diagnosis) => diagnosis.problems.map(({ code, level, detail, ...rest }) => ({ code, ...rest }));

test("a missing service names the service and says no installed plugin provides it; an unscoped one is a Fuyu service the app lacks", async () => {
  const { host } = await open({
    "data/plugins.yml": market("@ann/user") + market("@ann/old-app"),
    ...installed("@ann/user", user(["bob.calendar/v1"])),
    ...installed("@ann/old-app", user(["clock/v9"])),
  });
  assert.ok(await until(() => host.status().find((item) => item.id === "@ann/user")?.state === "waiting"));
  assert.deepEqual(codes(host.diagnose("@ann/user")), [{ code: "service-missing", service: "bob.calendar/v1", scope: "bob" }]);
  assert.deepEqual(host.diagnose("@ann/user").uses, [{ service: "bob.calendar/v1", required: true, provider: null, ready: false }]);
  assert.deepEqual(codes(host.diagnose("@ann/old-app")), [{ code: "app-service-missing", service: "clock/v9", current: "0.6.0" }]);
  assert.match(explainProblem(host.diagnose("@ann/user").problems[0]).message, /bob\.calendar\/v1, and no installed plugin provides it/);
});

test("a service whose provider failed, is off or is itself waiting names that provider and what is wrong with it", async () => {
  const { host } = await open({
    "data/plugins.yml": [market("@ann/weather"), market("@ann/widget"), market("@ann/maps", "  disabled: true\n"), market("@ann/route"), market("@ann/relay"), market("@ann/far")].join(""),
    ...installed("@ann/weather", provider("ann.weather/v1", "weather API key missing"), { provides: ["ann.weather/v1"] }),
    ...installed("@ann/widget", user(["ann.weather/v1"])),
    ...installed("@ann/maps", provider("ann.maps/v1"), { provides: ["ann.maps/v1"] }),
    ...installed("@ann/route", user(["ann.maps/v1"])),
    ...installed("@ann/relay", `export const name = "relay";\nexport const inject = ["bob.missing/v1"];\nexport function apply(ctx) {\n  ctx.services.provide({ name: "ann.relay/v1", methods: { now: {} }, events: {} }, { now: () => 1 });\n}\n`, { provides: ["ann.relay/v1"] }),
    ...installed("@ann/far", user(["ann.relay/v1"])),
  });
  assert.ok(await until(() => host.status().find((item) => item.id === "@ann/weather")?.state === "failed"));
  assert.deepEqual(codes(host.diagnose("@ann/widget")), [{ code: "service-provider-failed", service: "ann.weather/v1", provider: "@ann/weather", reason: "weather API key missing" }]);
  const weather = host.diagnose("@ann/weather");
  assert.equal(weather.problems[0].code, "start-failed");
  assert.equal(weather.problems[0].error, "weather API key missing");
  assert.deepEqual(weather.usedBy, [{ plugin: "@ann/widget", service: "ann.weather/v1", required: true }], "the provider lists who waits on it");
  assert.deepEqual(codes(host.diagnose("@ann/route")), [{ code: "service-provider-off", service: "ann.maps/v1", provider: "@ann/maps" }]);
  assert.deepEqual(codes(host.diagnose("@ann/maps")), [{ code: "turned-off" }]);
  assert.deepEqual(codes(host.diagnose("@ann/far")), [{ code: "service-provider-waiting", service: "ann.relay/v1", provider: "@ann/relay" }]);
  assert.deepEqual(explainProblem(host.diagnose("@ann/route").problems[0], "zh-CN"), {
    code: "service-provider-off",
    level: "error",
    message: "在等服务 ann.maps/v1：提供它的 @ann/maps 已停用。",
    fix: "在 设置 → 插件 里打开 @ann/maps。",
  });
});

test("engines that leave out this Fuyu, a missing package and a missing required plugin each get their own reason", async () => {
  const { host } = await open({
    "data/plugins.yml": market("@ann/future") + market("@ann/gone") + market("@ann/needs"),
    ...installed("@ann/future", user([]), {}, ">=0.9.0"),
    ...installed("@ann/needs", user([]), { requires: { "@ann/helper": "^1.0.0" } }),
  });
  assert.deepEqual(codes(host.diagnose("@ann/future")), [{ code: "engine-mismatch", range: ">=0.9.0", current: "0.6.0" }]);
  assert.equal(explainProblem(host.diagnose("@ann/future").problems[0]).message, "Needs Fuyu >=0.9.0; this is Fuyu 0.6.0.");
  assert.equal(host.diagnose("@ann/gone").problems[0].code, "package-missing");
  assert.deepEqual(codes(host.diagnose("@ann/needs")), [{ code: "required-plugin-missing", plugin: "@ann/helper", range: "^1.0.0" }]);
  assert.deepEqual(host.diagnose("@ann/needs").uses, [{ plugin: "@ann/helper", range: "^1.0.0", required: true, ready: false }]);
});

test("start failures are sorted by what threw: permissions, experimental services, configuration and service names", () => {
  const check = (error, expected) => assert.deepEqual((({ level, detail, ...rest }) => rest)(classifyFailure(error, String(error?.stack ?? error))), expected);
  check(serviceError("restricted", "a plugin installed by hand cannot use ctx.secrets", { capability: "secrets" }), { code: "permission-restricted", capability: "secrets" });
  check(serviceError("experimental-required", "x", { service: "pets/v1" }), { code: "experimental-undeclared", service: "pets/v1" });
  check(serviceError("service-scope", "@ann/a cannot provide bob.x/v1", { service: "bob.x/v1" }), { code: "service-name-not-allowed", service: "bob.x/v1", error: "@ann/a cannot provide bob.x/v1" });
  check(Object.assign(new Error("Access to this API has been restricted"), { code: "ERR_ACCESS_DENIED" }), { code: "permission-denied", error: "Access to this API has been restricted" });
  check(Object.assign(new TypeError("invalid config:"), { issues: [{ message: "expected number", path: ["interval"] }] }), { code: "config-invalid", error: "expected number (interval)" });
  check(new Error("boom"), { code: "start-failed", error: "boom" });
});

test("with a development plugin registered the host writes every plugin's diagnosis for the command line and logs the dev plugin's problems", async () => {
  const { host, data } = await open(
    {
      "data/plugins.yml": `- id: "@ann/dev"\n  source: dev\n  path: ../dev\n${market("@ann/weather")}`,
      "dev/package.json": manifest("@ann/dev"),
      "dev/dist/host.js": user(["ann.weather/v1"]),
      ...installed("@ann/weather", provider("ann.weather/v1", "no key"), { provides: ["ann.weather/v1"] }),
    },
    { watch: true },
  );
  const file = join(data, DEV_LOG_DIR, DEV_LOG_DIAGNOSIS);
  const read = () => (existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null);
  assert.ok(await until(() => read()?.plugins.find((item) => item.id === "@ann/dev")?.problems.length > 0));
  const snapshot = read();
  assert.equal(snapshot.pid, process.pid);
  assert.equal(snapshot.appVersion, "0.6.0");
  assert.equal(snapshot.plugins.find((item) => item.id === "@ann/dev").problems[0].code, "service-provider-failed");
  assert.equal(snapshot.plugins.find((item) => item.id === "@ann/weather").problems[0].code, "start-failed", "installed plugins are in the snapshot too, so their reasons can be read");
  const records = () => readFileSync(devLogFile(data, "@ann/dev"), "utf8").trim().split("\n").map((line) => JSON.parse(line));
  assert.ok(await until(() => existsSync(devLogFile(data, "@ann/dev")) && records().some((record) => record.kind === "diagnosis")));
  assert.equal(records().find((record) => record.kind === "diagnosis").problems[0].provider, "@ann/weather");
  await host.stop();
  assert.equal(existsSync(file), false, "a stopped host takes its diagnosis away");
});

test("a development plugin whose engines leave out this Fuyu still runs, and its diagnosis and development log warn about it", async () => {
  const { host, data } = await open(
    {
      "data/plugins.yml": `- id: "@ann/dev"\n  source: dev\n  path: ../dev\n${market("@ann/fits", "")}`,
      "dev/package.json": manifest("@ann/dev", {}, ">=0.9.0"),
      "dev/dist/host.js": user([]),
      ...installed("@ann/fits", user([]), {}, ">=0.5.0"),
    },
    { watch: true },
  );
  const diagnosis = host.diagnose("@ann/dev");
  assert.equal(diagnosis.state, "running");
  assert.deepEqual(codes(diagnosis), [{ code: "dev-engine-mismatch", range: ">=0.9.0", current: "0.6.0" }]);
  assert.equal(diagnosis.problems[0].level, "warning");
  assert.deepEqual(host.diagnose("@ann/fits").problems, [], "only development plugins get it; installed ones are refused instead");
  const records = () => readFileSync(devLogFile(data, "@ann/dev"), "utf8").trim().split("\n").map((line) => JSON.parse(line));
  assert.ok(await until(() => existsSync(devLogFile(data, "@ann/dev")) && records().some((record) => record.kind === "diagnosis")));
  const logged = records().find((record) => record.kind === "diagnosis");
  assert.equal(logged.level, "warn");
  assert.deepEqual(logged.problems.map((problem) => problem.code), ["dev-engine-mismatch"]);
});

test("without a development plugin nothing is written to disk", async () => {
  const { host, data } = await open({ "data/plugins.yml": market("@ann/user"), ...installed("@ann/user", user(["bob.calendar/v1"])) }, { watch: true });
  assert.equal(host.diagnose("@ann/user").problems[0].code, "service-missing");
  assert.equal(existsSync(join(data, DEV_LOG_DIR)), false);
});

test("waiting sub-host plugins explain restricted services and main-host-only seams instead of reporting no problems", async () => {
  const { host } = await open({
    "builtins/builtins.json": JSON.stringify({
      format: 1,
      plugins: [{ id: "agents", kind: "essential", root: "agents", host: "host.mjs", provides: ["approvals/v1"] }],
    }),
    "builtins/agents/host.mjs": provider("approvals/v1"),
    "data/plugins.yml": [
      '- id: "@ann/hand-approvals"\n  source: manual\n',
      '- id: "@ann/hand-island"\n  source: manual\n',
      '- id: "@ann/proc-ext"\n  source: market\n',
    ].join(""),
    ...installed("@ann/hand-approvals", user(["approvals/v1"]), { inject: { required: ["approvals/v1"] } }),
    ...installed("@ann/hand-island", user(["island"])),
    ...installed("@ann/proc-ext", user(["extensions"]), { isolation: "process", inject: { required: ["extensions"] } }),
  }, { tier: "main", builtins: (data) => join(data, "..", "builtins") });
  host.peer.statuses.set("@ann/hand-approvals", { id: "@ann/hand-approvals", state: "waiting", tier: "restricted", waitingFor: ["approvals/v1"] });
  host.peer.statuses.set("@ann/hand-island", { id: "@ann/hand-island", state: "waiting", tier: "restricted", waitingFor: ["island"] });
  host.isolated.statuses.set("@ann/proc-ext", { id: "@ann/proc-ext", state: "waiting", tier: "process", waitingFor: ["extensions"] });

  const approvalsDiag = host.diagnose("@ann/hand-approvals");
  assert.deepEqual(codes(approvalsDiag), [{ code: "service-restricted", service: "approvals/v1" }]);
  assert.deepEqual(approvalsDiag.uses, [{ service: "approvals/v1", required: true, provider: "agents", ready: false }]);

  const islandDiag = host.diagnose("@ann/hand-island");
  assert.deepEqual(codes(islandDiag), [{ code: "service-out-of-reach", service: "island" }]);
  assert.deepEqual(islandDiag.uses, [{ service: "island", required: true, provider: "host", ready: false }]);

  const procDiag = host.diagnose("@ann/proc-ext");
  assert.deepEqual(codes(procDiag), [{ code: "service-out-of-reach", service: "extensions" }]);
  assert.deepEqual(procDiag.uses, [{ service: "extensions", required: true, provider: "host", ready: false }]);
});

test("every code has an English and a Chinese message and fix that use the same placeholders", () => {
  const placeholders = (text) => [...text.matchAll(/\{([a-zA-Z]+)\}/g)].map((match) => match[1]).sort();
  for (const [code, entry] of Object.entries(DIAGNOSIS)) {
    for (const part of ["message", "fix"]) {
      assert.ok(entry.en[part] && entry["zh-CN"][part], `${code}.${part}`);
      assert.deepEqual(placeholders(entry["zh-CN"][part]), placeholders(entry.en[part]), `${code}.${part}`);
    }
  }
});

test("diagnosis keeps a complete first sentence even when an Error line follows", () => {
  assert.equal(
    classifyFailure(null, "the plugin host exited (exit code: 1) before it was ready\nError: Access to this API has been restricted").error,
    "the plugin host exited (exit code: 1) before it was ready",
  );
});

test("diagnosis picks the xxxError line instead of Node's file:line header for ESM link failures", async () => {
  const linkStack = [
    "file:///tmp/packages/@ann/bad/dist/host.js?fuyu-v=1:1",
    'import { noSuchExport } from "@fuyu/plugin-base/services";',
    "         ^^^^^^^^^^^^",
    "SyntaxError: The requested module '@fuyu/plugin-base/services' does not provide an export named 'noSuchExport'",
    "    at ModuleJobSync.instantiateSync (node:internal/modules/esm/module_job:635:19)",
  ].join("\n");
  assert.equal(
    classifyFailure(null, linkStack).error,
    "SyntaxError: The requested module '@fuyu/plugin-base/services' does not provide an export named 'noSuchExport'",
  );

  const { host } = await open({
    "data/plugins.yml": market("@ann/broken") + market("@ann/waiter"),
    ...installed(
      "@ann/broken",
      'import { noSuchExport } from "@fuyu/plugin-base/services";\nexport const name = "broken";\nexport function apply() { return noSuchExport; }\n',
      { provides: ["ann.broken/v1"] },
    ),
    ...installed("@ann/waiter", user(["ann.broken/v1"])),
  });
  assert.ok(await until(() => host.status().find((item) => item.id === "@ann/broken")?.state === "failed"));
  const waiterProblem = host.diagnose("@ann/waiter").problems[0];
  assert.equal(waiterProblem.code, "service-provider-failed");
  assert.match(waiterProblem.reason, /does not provide an export named 'noSuchExport'/);
  assert.doesNotMatch(waiterProblem.reason, /^file:\/\//);
});
