import assert from "node:assert/strict";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { formatRecord } from "../src/devlog/format.mjs";
import { devLogFile } from "../src/devlog/read.mjs";
import { MARKET_INDEX, diagnosisFile } from "../src/diag/read.mjs";
import { run } from "../src/index.mjs";
import { capture, tempDir, writeFiles } from "./helpers.mjs";

const hosts = [];
after(async () => {
  for (const host of hosts) await host.stop();
});

function manifest(name, app = {}) {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "示例", en: "Example" }, description: { "zh-CN": "示例插件", en: "An example plugin" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js", ...app },
  });
}

const user = (inject) => `export const name = "user";\nexport const inject = ${JSON.stringify(inject)};\nexport function apply() {}\n`;

async function until(check, ms = 8000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await new Promise((done) => setTimeout(done, 25));
  }
  return check();
}

async function running() {
  const root = tempDir("diag");
  const data = join(root, "data");
  writeFiles(root, {
    "data/plugins.yml": `- id: "@ann/dev"\n  source: dev\n  path: ../dev\n- id: "@ann/weather"\n  source: market\n- id: "@ann/cal"\n  source: market\n`,
    "dev/package.json": manifest("@ann/dev"),
    "dev/dist/host.js": user(["ann.weather/v1", "bob.calendar/v1"]),
    "data/packages/@ann/weather/package.json": manifest("@ann/weather", { provides: ["ann.weather/v1"] }),
    "data/packages/@ann/weather/dist/host.js": `export const name = "weather";\nexport function apply() {\n  throw new Error("weather API key missing");\n}\n`,
    "data/packages/@ann/cal/package.json": manifest("@ann/cal"),
    "data/packages/@ann/cal/dist/host.js": user(["clients"]),
    [`data/${MARKET_INDEX}`]: JSON.stringify({ plugins: [{ name: "@bob/calendar", versions: [{ version: "1.0.0", manifest: { provides: ["bob.calendar/v1"] } }] }] }),
  });
  const host = await startHost({ dir: data, appVersion: "0.6.0", watch: true });
  hosts.push(host);
  await host.settle();
  const written = () => {
    try {
      const diagnosed = JSON.parse(readFileSync(diagnosisFile(data), "utf8")).plugins.find((item) => item.id === "@ann/dev")?.problems.length === 2;
      const logged = readFileSync(devLogFile(data, "@ann/dev"), "utf8").split("\n").some((line) => line.includes('"kind":"status"') && line.includes('"state":"waiting"'));
      return diagnosed && logged;
    } catch {
      return false;
    }
  };
  assert.ok(await until(written), "the host wrote the diagnosis");
  return { root, data };
}

test("diag prints why a development plugin waits: the provider that failed, a service only the market has, and how to fix each", async () => {
  const { root, data } = await running();
  const plain = capture(join(root, "dev"));
  assert.equal(await run(["diag", "--data-dir", data], plain.io), 1, plain.stderr());
  const text = plain.stdout();
  assert.match(text, /^@ann\/dev \(1\.0\.0, dev\): waiting$/m);
  assert.match(text, /error +Waits for the service ann\.weather\/v1: @ann\/weather provides it but did not start \(its details in Fuyu's plugin settings say why\)\. \[service-provider-failed\]/);
  assert.match(text, /fix: Fix @ann\/weather first; its details in Fuyu > Settings > Plugins show why it did not start\./);
  assert.match(text, /Waits for the service bob\.calendar\/v1, and no installed plugin provides it\. \[service-missing\]\n +The market has @bob\/calendar, which provides it\./);
  assert.match(text, /depends on\n +ann\.weather\/v1 +from @ann\/weather \(failed\)\n +bob\.calendar\/v1 +nobody provides it/);

  const provider = capture(root);
  assert.equal(await run(["diag", "@ann/weather", "--data-dir", data, "--locale", "zh-CN"], provider.io), 1);
  assert.match(provider.stdout(), /启动时出错：its details in Fuyu's plugin settings say why \[start-failed\]/);
  assert.match(provider.stdout(), /used by\n +@ann\/dev +through ann\.weather\/v1/);

  const json = capture(root);
  assert.equal(await run(["diag", "@ann/dev", "--json", "--data-dir", data], json.io), 1);
  const report = JSON.parse(json.stdout());
  assert.equal(report.live, true);
  assert.equal(report.appVersion, "0.6.0");
  assert.deepEqual(report.plugin.problems.map((problem) => problem.code), ["service-provider-failed", "service-missing"]);
  assert.deepEqual(report.plugin.problems[1].market, ["@bob/calendar"]);
  assert.match(report.plugin.problems[0].fix, /^Fix @ann\/weather first/);
  assert.equal(report.devLog.status.state, "waiting", "a development plugin also carries its last state from the development log");

  const ok = capture(root);
  assert.equal(await run(["diag", "@ann/cal", "--data-dir", data], ok.io), 0, "a running plugin with nothing wrong exits 0");
  assert.match(ok.stdout(), /ok +nothing keeps it from running\n +depends on\n +clients +from Fuyu\n +used by\n +nobody/);

  const all = capture(root);
  assert.equal(await run(["diag", "--all", "--data-dir", data], all.io), 1, "--all exits 1 while any plugin has an error");
  assert.match(all.stdout(), /^@ann\/weather +failed +It failed while starting: its details in Fuyu's plugin settings say why$/m);
  assert.match(all.stdout(), /^@ann\/cal +running$/m);
});

test("with Fuyu not running diag says so and falls back to the development log", async () => {
  const data = tempDir("offline");
  const file = devLogFile(data, "@ann/dev");
  mkdirSync(dirname(file), { recursive: true });
  const problem = { code: "required-plugin-off", level: "error", plugin: "@ann/helper", range: "^1.0.0" };
  writeFileSync(file, [{ at: 1, kind: "status", level: "info", state: "waiting" }, { at: 2, kind: "diagnosis", level: "error", problems: [problem] }].map((record) => `${JSON.stringify(record)}\n`).join(""));
  writeFileSync(diagnosisFile(data), JSON.stringify({ pid: 99999999, plugins: [] }));
  const plain = capture(tempDir("cwd"));
  assert.equal(await run(["diag", "@ann/dev", "--data-dir", data], plain.io), 1);
  assert.match(plain.stdout(), /no live diagnosis in .*: Fuyu is not running/);
  assert.match(plain.stdout(), /last state in the development log \(.+\): waiting\n +error +Needs the plugin @ann\/helper \^1\.0\.0, which is installed but turned off\./);
  assert.match(formatRecord({ at: 2, kind: "diagnosis", level: "error", problems: [problem] }), /diag +Needs the plugin @ann\/helper .+\n +fix: Turn on @ann\/helper in Settings → Plugins\.$/, "the dev terminal shows the reason and the fix too");
});
