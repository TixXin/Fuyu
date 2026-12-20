import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { INTERFACES } from "@fuyu/plugin-base/protocol";
import { checkCompat, neededVersion, stableNames } from "../src/compat.mjs";
import { check, run } from "../src/index.mjs";
import { capture, copyFixture, editJson, writeFiles } from "./helpers.mjs";

const hello = (edit) => copyFixture("hello", (root) => editJson(join(root, "package.json"), edit));
const tooLow = (result) => result.errors.filter((issue) => issue.code === "engines-too-low");

test("check stops a plugin whose required interfaces came after its engines floor, and names the range that fits", async () => {
  const dir = hello((pkg) => {
    pkg.fuyu.inject.required.push("activities");
    pkg.fuyu.slots.push("side-dock.action/v1");
  });
  const errors = tooLow(await check(dir));
  assert.deepEqual(errors.map((issue) => issue.path), ["fuyu.inject.required[1]", "fuyu.slots[1]"]);
  assert.match(errors[0].message, /^"activities" came in Fuyu 0\.3\.15-beta\.3, but engines\.fuyu ">=0\.3\.11" lets Fuyu 0\.3\.11 install the plugin: write ">=0\.3\.15-beta\.3", or move it to fuyu\.inject\.optional/);
  assert.match(errors[1].message, /"side-dock\.action\/v1" came in Fuyu 0\.3\.15-beta\.2, .*write ">=0\.3\.15-beta\.3"$/, "every error names the one range that fits them all");
  const out = capture(dir);
  assert.equal(await run(["check"], out.io), 1);
  assert.match(out.stderr(), /error: fuyu\.inject\.required\[1\]: .* \[engines-too-low\]/);
});

test("window code that imports fuyu-plugin/ui needs the Fuyu where the kit became stable", async () => {
  const usesUi = (range) =>
    copyFixture("hello", (root) => {
      writeFiles(root, { "src/island.tsx": `import { Button } from "fuyu-plugin/ui";\nexport default function apply(ctx: any) {\n  ctx.slots.add("island.dev/v1", { id: "hello", component: () => <Button>Hi</Button> });\n}\n` });
      editJson(join(root, "package.json"), (pkg) => (pkg.engines.fuyu = range));
    });
  const low = tooLow(await check(usesUi(">=0.3.15")));
  assert.equal(low.length, 1);
  assert.match(low[0].message, /^window code imports "fuyu-plugin\/ui" \(ui\/v1\), which came in Fuyu 0\.3\.16-beta\.2, .*write ">=0\.3\.16-beta\.2"$/);
  assert.deepEqual(tooLow(await check(usesUi(">=0.3.16-beta.2"))), []);
});

test("a floor that already has them, optional injects and the interfaces every plugin Fuyu has pass", async () => {
  for (const range of [">=0.3.15-beta.3", ">=0.3.15", "^0.3.16-beta.1"]) {
    assert.deepEqual(tooLow(await check(hello((pkg) => ((pkg.engines.fuyu = range), pkg.fuyu.inject.required.push("activities"))))), [], range);
  }
  assert.deepEqual(tooLow(await check(hello((pkg) => (pkg.fuyu.inject.optional = ["activities", "system-context/v1"])))), [], "an optional inject is how a plugin keeps running on an older Fuyu");
  for (const range of ["*", ">=0.3.10"]) assert.deepEqual(tooLow(await check(hello((pkg) => (pkg.engines.fuyu = range)))), [], range);
  const star = tooLow(await check(hello((pkg) => ((pkg.engines.fuyu = "*"), pkg.fuyu.inject.required.push("locale")))));
  assert.match(star[0].message, /lets Fuyu 0\.3\.11 install the plugin: write ">=0\.3\.14-beta\.3"/, "no Fuyu before 0.3.11 runs plugins, so the floor counts from there");
});

test("an extends: condition needs the Fuyu that knows it, because an older one refuses the whole package.json", async () => {
  const activated = (range, condition) => hello((pkg) => ((pkg.engines.fuyu = range), (pkg.fuyu.activation = [condition])));
  const low = tooLow(await check(activated(">=0.3.17", "extends:search/v1")));
  assert.deepEqual(low.map((issue) => issue.path), ["fuyu.activation[0]"]);
  assert.match(low[0].message, /^"extends:" came in Fuyu 0\.3\.18-beta\.1, .*write ">=0\.3\.18-beta\.1"$/);
  assert.deepEqual(tooLow(await check(activated(">=0.3.18-beta.1", "extends:search/v1"))), []);
  assert.deepEqual(tooLow(await check(activated(">=0.3.17", "window:island"))), [], "Fuyu 0.3.17 already knows this one");
});

test("code that touches ctx.lifecycle needs the Fuyu that has it, guarded or not, because reading it on an older one throws", async () => {
  for (const line of ["ctx.lifecycle?.onSuspend(() => 1);", 'const lifecycle = ctx.lifecycle;\n  if (typeof lifecycle?.onResume === "function") lifecycle.onResume(() => undefined);']) {
    const using = (range) =>
      copyFixture("hello", (root) => {
        writeFiles(root, { "src/extra.ts": `export function extra(ctx: any) {\n  ${line}\n}\n` });
        editJson(join(root, "package.json"), (pkg) => (pkg.engines.fuyu = range));
      });
    assert.deepEqual(tooLow(await check(using(">=0.3.17"))).map((issue) => issue.path), ["fuyu.host"], line);
    assert.deepEqual(tooLow(await check(using(">=0.3.18-beta.1"))), [], line);
  }
});

test("a deprecated interface gets a warning that names what to use, whether it is required or optional", () => {
  const interfaces = {
    "old/v1": { kind: "service", since: "0.3.11", deprecated: { since: "0.3.20", use: "new/v1" } },
    "new/v1": { kind: "service", since: "0.3.20" },
    "island.old/v1": { kind: "slot", since: "0.3.11", deprecated: { since: "0.3.21", note: "the island has no such place any more" } },
  };
  const pkg = { engines: { fuyu: ">=0.3.11" }, fuyu: { inject: { optional: ["old/v1"] }, slots: ["island.old/v1"] } };
  const { errors, warnings } = checkCompat(pkg, { interfaces, floor: "0.3.11" });
  assert.deepEqual(errors, []);
  assert.deepEqual(warnings, [
    { path: "fuyu.inject.optional[0]", code: "deprecated", message: '"old/v1" is deprecated since Fuyu 0.3.20: use "new/v1" instead' },
    { path: "fuyu.slots[0]", code: "deprecated", message: '"island.old/v1" is deprecated since Fuyu 0.3.21 (the island has no such place any more)' },
  ]);
});

test("the stable names come from the table, with the names graduated interfaces were listed under while experimental", () => {
  const names = stableNames();
  for (const name of ["accounts/v1", "system-context/v1", "ui/v1", "windows", "windows/v1", "plugin-window.view/v1", "timers/v1"]) assert.ok(names.includes(name), name);
  assert.deepEqual(stableNames({ "next/v1": { kind: "service", since: "0.3.20", experimental: true }, "done/v1": { kind: "service", since: "0.3.12" } }), ["done/v1"]);
  assert.equal(neededVersion({ fuyu: { inject: { required: ["clients", "secrets/v1"], optional: ["accounts/v1"] }, slots: ["island.page/v1"] } }), INTERFACES["secrets/v1"].since);
  assert.equal(neededVersion({ fuyu: { inject: { required: ["clients"] } } }), "0.3.11");
});

test("check stops a plugin whose built host code statically imports a newer named export from @fuyu/plugin-base/services", async () => {
  const withNamed = (range, code, extra = () => {}) =>
    copyFixture("hello", (root) => {
      writeFiles(root, { "src/host.ts": code });
      editJson(join(root, "package.json"), (pkg) => {
        pkg.engines.fuyu = range;
        extra(pkg);
      });
    });
  const bioCode = 'import { biometricsV1 as bio } from "@fuyu/plugin-base/services";\nexport function apply() { return bio.name; }\n';
  const lowBio = tooLow(await check(withNamed(">=0.3.18-beta.3", bioCode, (pkg) => { pkg.fuyu.inject.optional = ["biometrics/v1"]; })));
  assert.equal(lowBio.length, 1);
  assert.equal(lowBio[0].path, "fuyu.host");
  assert.match(lowBio[0].message, /host code imports "biometricsV1" from "@fuyu\/plugin-base\/services", which came in Fuyu 0\.3\.18-beta\.4, .*write ">=0\.3\.18-beta\.4"/);
  assert.deepEqual(tooLow(await check(withNamed(">=0.3.18-beta.4", bioCode))), []);

  const storageCode = 'import { pluginStorageV1 } from "@fuyu/plugin-base/services";\nexport function apply() { return pluginStorageV1.name; }\n';
  const lowStorage = tooLow(await check(withNamed(">=0.3.17-beta.5", storageCode)));
  assert.equal(lowStorage.length, 1);
  assert.match(lowStorage[0].message, /"pluginStorageV1" from "@fuyu\/plugin-base\/services", which came in Fuyu 0\.3\.17, .*write ">=0\.3\.17"/);
  assert.deepEqual(tooLow(await check(withNamed(">=0.3.17", storageCode))), []);

  const nsCode = 'import * as hostServices from "@fuyu/plugin-base/services";\nexport function apply() { return hostServices.biometricsV1?.name; }\n';
  assert.deepEqual(tooLow(await check(withNamed(">=0.3.11", nsCode))), [], "namespace imports do not fail ESM linking on older hosts");

  const viaCatalog = 'import { messagesV1 } from "@fuyu/plugin-services";\nexport function apply() { return messagesV1.name; }\n';
  assert.deepEqual(tooLow(await check(withNamed(">=0.3.11", viaCatalog))), [], "plugin-services uses namespace lookup for newer exports");
});

test("check stops window code that statically imports a newer named export from fuyu-plugin/ui", async () => {
  const withUi = (range, importName) =>
    copyFixture("hello", (root) => {
      writeFiles(root, {
        "src/island.tsx": `import { ${importName} } from "fuyu-plugin/ui";\nexport default function apply(ctx: any) {\n  ctx.slots.add("island.dev/v1", { id: "hello", component: () => <div>{String(Boolean(${importName}))}</div> });\n}\n`,
      });
      editJson(join(root, "package.json"), (pkg) => (pkg.engines.fuyu = range));
    });
  const lowDialog = tooLow(await check(withUi(">=0.3.16-beta.2", "Dialog")));
  assert.equal(lowDialog.length, 1);
  assert.equal(lowDialog[0].path, "fuyu.client");
  assert.match(lowDialog[0].message, /window code imports "Dialog" from "fuyu-plugin\/ui", which came in Fuyu 0\.3\.17, .*write ">=0\.3\.17"/);
  assert.deepEqual(tooLow(await check(withUi(">=0.3.17", "Dialog"))), []);

  const lowLocale = tooLow(await check(withUi(">=0.3.17", "usePluginLocale")));
  assert.equal(lowLocale.length, 1);
  assert.match(lowLocale[0].message, /window code imports "usePluginLocale" from "fuyu-plugin\/ui", which came in Fuyu 0\.3\.18-beta\.1, .*write ">=0\.3\.18-beta\.1"/);
  assert.deepEqual(tooLow(await check(withUi(">=0.3.18-beta.1", "usePluginLocale"))), []);
});
