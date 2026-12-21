import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { INTERFACES } from "@fuyu/plugin-base/protocol";
import { checkCompat, neededVersion, stableNames, usedFeatures } from "../src/compat.mjs";
import { build, check, run } from "../src/index.mjs";
import { capture, editJson, tempDir, writeFiles } from "./helpers.mjs";

const tooLow = (result) => result.errors.filter((issue) => issue.code === "engines-too-low");

function basePkg(edit = () => {}) {
  const pkg = {
    name: "@someone/fuyu-hello",
    version: "1.0.0",
    type: "module",
    description: "Says hello on the island",
    license: "MIT",
    repository: "github:someone/fuyu-hello",
    engines: { fuyu: ">=0.3.11" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "你好", en: "Hello" },
      description: { "zh-CN": "在岛上打个招呼", en: "Says hello on the island" },
      icon: "assets/icon.svg",
      categories: ["developer"],
      host: "dist/host.js",
      inject: { required: ["clients"] },
      slots: ["island.dev/v1"],
    },
  };
  edit(pkg);
  return pkg;
}

function makeHost(edit = () => {}, files = {}) {
  const dir = tempDir("compat-host");
  writeFiles(dir, {
    "package.json": `${JSON.stringify(basePkg(edit), null, 2)}\n`,
    "assets/icon.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"/>\n",
    "src/host.ts": "export function apply() {}\n",
    ...files,
  });
  return dir;
}

function makeClient(islandCode, edit = () => {}) {
  const dir = tempDir("compat-client");
  const pkg = basePkg((value) => {
    delete value.fuyu.host;
    value.fuyu.client = { island: "dist/island.js" };
    edit(value);
  });
  writeFiles(dir, {
    "package.json": `${JSON.stringify(pkg, null, 2)}\n`,
    "assets/icon.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"/>\n",
    "src/island.tsx": islandCode,
  });
  return dir;
}

test("check stops a plugin whose required interfaces came after its engines floor, and names the range that fits", async () => {
  const dir = makeHost((pkg) => {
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
  const code = `import { Button } from "fuyu-plugin/ui";\nexport default function apply(ctx: any) {\n  ctx.slots.add("island.dev/v1", { id: "hello", component: () => <Button>Hi</Button> });\n}\n`;
  const dir = makeClient(code, (pkg) => (pkg.engines.fuyu = ">=0.3.15"));
  const low = tooLow(await check(dir));
  assert.equal(low.length, 1);
  assert.match(low[0].message, /^window code imports "fuyu-plugin\/ui" \(ui\/v1\), which came in Fuyu 0\.3\.16-beta\.2, .*write ">=0\.3\.16-beta\.2"$/);
  editJson(join(dir, "package.json"), (pkg) => (pkg.engines.fuyu = ">=0.3.16-beta.2"));
  assert.deepEqual(tooLow(await check(dir)), []);
});

test("a floor that already has them, optional injects and the interfaces every plugin Fuyu has pass", () => {
  for (const range of [">=0.3.15-beta.3", ">=0.3.15", "^0.3.16-beta.1"]) {
    assert.deepEqual(tooLow(checkCompat(basePkg((pkg) => ((pkg.engines.fuyu = range), pkg.fuyu.inject.required.push("activities"))))), [], range);
  }
  assert.deepEqual(tooLow(checkCompat(basePkg((pkg) => (pkg.fuyu.inject.optional = ["activities", "system-context/v1"])))), [], "an optional inject is how a plugin keeps running on an older Fuyu");
  for (const range of ["*", ">=0.3.10"]) assert.deepEqual(tooLow(checkCompat(basePkg((pkg) => (pkg.engines.fuyu = range)))), [], range);
  const star = tooLow(checkCompat(basePkg((pkg) => ((pkg.engines.fuyu = "*"), pkg.fuyu.inject.required.push("locale")))));
  assert.match(star[0].message, /lets Fuyu 0\.3\.11 install the plugin: write ">=0\.3\.14-beta\.3"/, "no Fuyu before 0.3.11 runs plugins, so the floor counts from there");
});

test("an extends: condition needs the Fuyu that knows it, because an older one refuses the whole package.json", async () => {
  const dir = makeHost((pkg) => ((pkg.engines.fuyu = ">=0.3.17"), (pkg.fuyu.activation = ["extends:search/v1"])));
  const low = tooLow(await check(dir));
  assert.deepEqual(low.map((issue) => issue.path), ["fuyu.activation[0]"]);
  assert.match(low[0].message, /^"extends:" came in Fuyu 0\.3\.18-beta\.1, .*write ">=0\.3\.18-beta\.1"$/);
  assert.deepEqual(tooLow(checkCompat(basePkg((pkg) => ((pkg.engines.fuyu = ">=0.3.18-beta.1"), (pkg.fuyu.activation = ["extends:search/v1"]))))), []);
  assert.deepEqual(tooLow(checkCompat(basePkg((pkg) => ((pkg.engines.fuyu = ">=0.3.17"), (pkg.fuyu.activation = ["window:island"]))))), [], "Fuyu 0.3.17 already knows this one");
});

test("code that touches ctx.lifecycle needs the Fuyu that has it, guarded or not, because reading it on an older one throws", async () => {
  const forms = [
    "ctx.lifecycle?.onSuspend(() => 1);",
    'const lifecycle = ctx.lifecycle;\n  if (typeof lifecycle?.onResume === "function") lifecycle.onResume(() => undefined);',
  ];
  for (const line of forms) {
    assert.deepEqual(usedFeatures(`export function extra(ctx: any) {\n  ${line}\n}\n`), ["ctx.lifecycle"], line);
  }
  const dir = makeHost(
    (pkg) => (pkg.engines.fuyu = ">=0.3.17"),
    { "src/extra.ts": `export function extra(ctx: any) {\n  ${forms[0]}\n}\n` },
  );
  assert.deepEqual(tooLow(await check(dir)).map((issue) => issue.path), ["fuyu.host"]);
  editJson(join(dir, "package.json"), (pkg) => (pkg.engines.fuyu = ">=0.3.18-beta.1"));
  assert.deepEqual(tooLow(await check(dir)), []);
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
  const bioCode = 'import { biometricsV1 as bio } from "@fuyu/plugin-base/services";\nexport function apply() { return bio.name; }\n';
  const bioDir = makeHost(
    (pkg) => {
      pkg.engines.fuyu = ">=0.3.18-beta.3";
      pkg.fuyu.inject.optional = ["biometrics/v1"];
    },
    { "src/host.ts": bioCode },
  );
  const lowBio = tooLow(await check(bioDir));
  assert.equal(lowBio.length, 1);
  assert.equal(lowBio[0].path, "fuyu.host");
  assert.match(lowBio[0].message, /host code imports "biometricsV1" from "@fuyu\/plugin-base\/services", which came in Fuyu 0\.3\.18-beta\.4, .*write ">=0\.3\.18-beta\.4"/);
  editJson(join(bioDir, "package.json"), (pkg) => (pkg.engines.fuyu = ">=0.3.18-beta.4"));
  assert.deepEqual(tooLow(await check(bioDir)), []);

  const storageCode = 'import { pluginStorageV1 } from "@fuyu/plugin-base/services";\nexport function apply() { return pluginStorageV1.name; }\n';
  const storageBuilt = await build(
    makeHost((pkg) => (pkg.engines.fuyu = ">=0.3.17-beta.5"), { "src/host.ts": storageCode }),
    { outDir: tempDir("compat-storage-out") },
  );
  const lowStorage = tooLow(checkCompat(storageBuilt.manifest, { imports: storageBuilt.namedImports }));
  assert.equal(lowStorage.length, 1);
  assert.match(lowStorage[0].message, /"pluginStorageV1" from "@fuyu\/plugin-base\/services", which came in Fuyu 0\.3\.17, .*write ">=0\.3\.17"/);
  assert.deepEqual(tooLow(checkCompat({ ...storageBuilt.manifest, engines: { fuyu: ">=0.3.17" } }, { imports: storageBuilt.namedImports })), []);
});

test("namespace imports and @fuyu/plugin-services do not fail compat check on older hosts", async () => {
  const nsCode = 'import * as hostServices from "@fuyu/plugin-base/services";\nexport function apply() { return hostServices.biometricsV1?.name; }\n';
  const nsBuilt = await build(makeHost(() => {}, { "src/host.ts": nsCode }), { outDir: tempDir("compat-ns-out") });
  assert.deepEqual(tooLow(checkCompat(nsBuilt.manifest, { imports: nsBuilt.namedImports })), [], "namespace imports do not fail ESM linking on older hosts");

  const viaCatalog = 'import { messagesV1 } from "@fuyu/plugin-services";\nexport function apply() { return messagesV1.name; }\n';
  const catalogBuilt = await build(makeHost(() => {}, { "src/host.ts": viaCatalog }), { outDir: tempDir("compat-catalog-out") });
  assert.deepEqual(tooLow(checkCompat(catalogBuilt.manifest, { imports: catalogBuilt.namedImports })), [], "plugin-services uses namespace lookup for newer exports");
});

test("check stops window code that statically imports a newer named export from fuyu-plugin/ui", async () => {
  const uiCode = (importName) =>
    `import { ${importName} } from "fuyu-plugin/ui";\nexport default function apply(ctx: any) {\n  ctx.slots.add("island.dev/v1", { id: "hello", component: () => <div>{String(Boolean(${importName}))}</div> });\n}\n`;
  const dialogDir = makeClient(uiCode("Dialog"), (pkg) => (pkg.engines.fuyu = ">=0.3.16-beta.2"));
  const lowDialog = tooLow(await check(dialogDir));
  assert.equal(lowDialog.length, 1);
  assert.equal(lowDialog[0].path, "fuyu.client");
  assert.match(lowDialog[0].message, /window code imports "Dialog" from "fuyu-plugin\/ui", which came in Fuyu 0\.3\.17, .*write ">=0\.3\.17"/);
  editJson(join(dialogDir, "package.json"), (pkg) => (pkg.engines.fuyu = ">=0.3.17"));
  assert.deepEqual(tooLow(await check(dialogDir)), []);

  const localeBuilt = await build(makeClient(uiCode("usePluginLocale"), (pkg) => (pkg.engines.fuyu = ">=0.3.17")), { outDir: tempDir("compat-locale-out") });
  const lowLocale = tooLow(checkCompat(localeBuilt.manifest, { modules: localeBuilt.sharedModules, imports: localeBuilt.namedImports }));
  assert.equal(lowLocale.length, 1);
  assert.match(lowLocale[0].message, /window code imports "usePluginLocale" from "fuyu-plugin\/ui", which came in Fuyu 0\.3\.18-beta\.1, .*write ">=0\.3\.18-beta\.1"/);
  assert.deepEqual(tooLow(checkCompat({ ...localeBuilt.manifest, engines: { fuyu: ">=0.3.18-beta.1" } }, { modules: localeBuilt.sharedModules, imports: localeBuilt.namedImports })), []);
});
