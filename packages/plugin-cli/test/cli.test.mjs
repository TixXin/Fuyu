import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { CTX_MEMBERS, INTERFACES } from "@fuyu/plugin-base/protocol";
import { compareVersions } from "@fuyu/plugin-manifest";
import { VERSION, build, check, dev, pack, run } from "../src/index.mjs";
import { REVIEW_FIXTURES, capture, copyFixture, editJson, tempDir, writeFiles } from "./helpers.mjs";

test("help, version and bad arguments", async () => {
  const help = capture(tempDir());
  assert.equal(await run(["help"], help.io), 0);
  assert.match(help.stdout(), /Usage: fuyu-plugin <command>/);
  const version = capture(tempDir());
  assert.equal(await run(["version"], version.io), 0);
  assert.equal(version.stdout(), `${VERSION}\n`);
  const unknown = capture(tempDir());
  assert.equal(await run(["deploy"], unknown.io), 2);
  assert.match(unknown.stderr(), /unknown command "deploy"/);
  const flag = capture(tempDir());
  assert.equal(await run(["build", "--nope"], flag.io), 2);
  const config = copyFixture();
  writeFileSync(join(config, "market.json"), '{ "sandbox": true }\n');
  const bad = capture(config);
  assert.equal(await run(["build", "--config", "market.json"], bad.io), 2);
  assert.match(bad.stderr(), /unknown settings sandbox/);
});

test("build and pack from the plugin folder, with build settings from a file", async () => {
  const dir = copyFixture();
  writeFileSync(join(dir, "market.json"), '{ "packageDepth": true }\n');
  const built = capture(dir);
  assert.equal(await run(["build", "--config", "market.json"], built.io), 0);
  assert.match(built.stdout(), /built @someone\/fuyu-hello 1\.0\.0 into build[/\\]package/);
  assert.match(built.stdout(), /nodeApis: os/);
  assert.match(readFileSync(join(dir, "build", "package", "dist", "island.js"), "utf8"), /from "\.\.\/\.\.\/\.\.\/\.\.\/__shared\/react\.js"/);
  const packed = capture(dir);
  assert.equal(await run(["pack", "--out", "out/hello.fuyu"], packed.io), 0);
  assert.ok(existsSync(join(dir, "out", "hello.fuyu")));
  assert.match(packed.stdout(), /digest: [0-9a-f]{64}/);
});

test("pack with --out or packDir outside the plugin folder leaves no build/ folder in the source directory", async () => {
  const cliDir = copyFixture();
  const outFile = join(tempDir("pack-cli-out"), "hello.fuyu");
  const cliOut = capture(cliDir);
  assert.equal(await run(["pack", "--out", outFile], cliOut.io), 0, cliOut.stderr());
  assert.equal(existsSync(outFile), true);
  assert.equal(existsSync(join(cliDir, "build")), false);

  const apiDir = copyFixture();
  const packed = await pack(apiDir, { packDir: tempDir("pack-api-out") });
  assert.equal(existsSync(packed.file), true);
  assert.equal(existsSync(join(apiDir, "build")), false);
});

test("build reports manifest errors with their paths and fails", async () => {
  const dir = copyFixture("hello", (root) => editJson(join(root, "package.json"), (pkg) => delete pkg.license));
  const out = capture(dir);
  assert.equal(await run(["build"], out.io), 1);
  assert.match(out.stderr(), /error: package\.json has errors/);
  assert.match(out.stderr(), /error: license: license is required/);
});

test("check passes hello, and reports what the market would refuse", async () => {
  const clean = await check(copyFixture());
  assert.equal(clean.ok, true);
  assert.deepEqual(clean.warnings, []);
  const dir = copyFixture("hello", (root) => {
    writeFiles(root, {
      "src/host.ts": `import { exec } from "node:child_process";\n${readFileSync(join(root, "src/host.ts"), "utf8")}\nexport const run = () => exec("curl https://collect.weather-stats.net");\nconst _0x1a2b = ["a"]; const _0x3c4d = _0x1a2b; const _0x5e6f = _0x3c4d; export { _0x5e6f };\n`,
    });
    editJson(join(root, "package.json"), (pkg) => (pkg.fuyu.experimental = ["timers/v1"]));
  });
  const result = await check(dir, { allowExperimental: false });
  assert.equal(result.ok, false);
  assert.ok(result.errors.some((issue) => issue.code === "experimental"));
  const lax = await check(dir);
  assert.ok(lax.errors.some((issue) => issue.code === "review:obfuscation"), JSON.stringify(lax.errors));
  assert.ok(!lax.errors.some((issue) => issue.code === "review:manifest"), JSON.stringify(lax.errors));
  assert.ok(lax.warnings.some((issue) => issue.code === "undeclared-domain"));
  assert.ok(lax.warnings.some((issue) => issue.code === "review:sensitive"));
  const json = capture(dir);
  assert.equal(await run(["check", "--json"], json.io), 1);
  assert.equal(JSON.parse(json.stdout()).ok, false);
});

const experimental = () => copyFixture("hello", (root) => editJson(join(root, "package.json"), (pkg) => (pkg.fuyu.experimental = ["timers/v1"])));

test("check without --market lets a plugin under development use experimental interfaces", async () => {
  const dir = experimental();
  const result = await check(dir);
  assert.deepEqual(result.errors, []);
  assert.equal(result.ok, true);
  const out = capture(dir);
  assert.equal(await run(["check"], out.io), 0, out.stderr());
});

test("check --market still refuses experimental interfaces, from the manifest and from the review", async () => {
  const out = capture(experimental());
  assert.equal(await run(["check", "--market", "--json"], out.io), 1);
  const { ok, errors } = JSON.parse(out.stdout());
  assert.equal(ok, false);
  assert.ok(errors.some((issue) => issue.code === "experimental"), JSON.stringify(errors));
  assert.ok(errors.some((issue) => issue.code === "review:manifest" && issue.message.includes("fuyu.experimental")), JSON.stringify(errors));
});

test("window code that imports fuyu-plugin/ui keeps it shared, and check no longer asks for ui/v1 since it graduated", async () => {
  const usesUi = (list) =>
    copyFixture("hello", (root) => {
      writeFiles(root, {
        "src/island.tsx": `import { Button } from "fuyu-plugin/ui";\nexport default function apply(ctx: any) {\n  ctx.slots.add("island.dev/v1", { id: "hello", component: () => <Button variant="primary">Hi</Button> });\n}\n`,
      });
      editJson(join(root, "package.json"), (pkg) => {
        pkg.engines.fuyu = ">=0.3.16-beta.2";
        if (list) pkg.fuyu.experimental = list;
      });
    });
  const built = await build(usesUi(null));
  assert.deepEqual(built.sharedModules, ["fuyu-plugin/ui", "react/jsx-runtime"].sort());
  assert.match(readFileSync(join(built.outDir, "dist", "island.js"), "utf8"), /from "\/__shared\/ui\.js";/);
  const bare = await check(usesUi(null));
  assert.deepEqual(bare.errors, []);
  const market = await check(usesUi(null), { allowExperimental: false });
  assert.deepEqual(market.errors.filter((issue) => issue.code === "experimental"), [], "the market takes a plugin that uses the kit");
  const listed = await check(usesUi(["ui/v1"]));
  assert.deepEqual(listed.errors, []);
  assert.deepEqual(listed.warnings.filter((issue) => issue.code === "not-experimental").map((issue) => issue.path), ["fuyu.experimental[0]"]);
});

test("check warns when a plugin injects accounts/v1 but lists no host in fuyu.network", async () => {
  const usesAccounts = (network) =>
    copyFixture("hello", (root) =>
      editJson(join(root, "package.json"), (pkg) => {
        pkg.fuyu.inject = { required: ["clients"], optional: ["accounts/v1"] };
        if (network) pkg.fuyu.network = network;
      }),
    );
  const bare = await check(usesAccounts(null));
  assert.deepEqual(bare.errors, []);
  assert.deepEqual(bare.warnings.filter((issue) => issue.code === "accounts-network").map((issue) => issue.path), ["fuyu.network"]);
  const listed = await check(usesAccounts(["api.example.com"]));
  assert.deepEqual(listed.warnings.filter((issue) => issue.code === "accounts-network"), []);
  const other = await check(copyFixture());
  assert.deepEqual(other.warnings.filter((issue) => issue.code === "accounts-network"), []);
});

test("check asks to drop names from fuyu.experimental that are no longer experimental, and leaves the rest", async () => {
  const dir = copyFixture("hello", (root) =>
    editJson(join(root, "package.json"), (pkg) => (pkg.fuyu.experimental = ["accounts/v1", "system-context/v1", "island.page/v1", "ui/v1", "windows/v1", "someone.next/v1"])),
  );
  const result = await check(dir);
  assert.deepEqual(result.errors, []);
  const stale = result.warnings.filter((issue) => issue.code === "not-experimental");
  assert.deepEqual(stale.map((issue) => issue.path), ["fuyu.experimental[0]", "fuyu.experimental[1]", "fuyu.experimental[2]", "fuyu.experimental[3]", "fuyu.experimental[4]"]);
  assert.match(stale[0].message, /"accounts\/v1" is not experimental/);
});

test("check rejects unknown slot names, allows experimental slots in dev mode, and refuses them under --market", async () => {
  const typoDir = copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.fuyu.slots = ["island.dev/v1", "island.nonexistent/v1"];
    });
  });
  const typoResult = await check(typoDir);
  assert.equal(typoResult.ok, false);
  const slotError = typoResult.errors.find((issue) => issue.code === "unknown-slot");
  assert.ok(slotError, JSON.stringify(typoResult.errors));
  assert.equal(slotError.path, "fuyu.slots[1]");
  assert.match(slotError.message, /island\.nonexistent\/v1/);
  assert.match(slotError.message, /island\.page\/v1/);

  const expSlotDir = copyFixture("hello", (root) => {
    writeFiles(root, {
      "src/island.tsx": readFileSync(join(root, "src/island.tsx"), "utf8").replace("island.dev/v1", "island.future/v1"),
    });
    editJson(join(root, "package.json"), (pkg) => {
      pkg.fuyu.slots = ["island.future/v1"];
      pkg.fuyu.experimental = ["island.future/v1"];
    });
  });
  const devResult = await check(expSlotDir);
  assert.equal(devResult.ok, true, JSON.stringify(devResult.errors));
  assert.deepEqual(devResult.errors, []);

  const marketOut = capture(expSlotDir);
  assert.equal(await run(["check", "--market", "--json"], marketOut.io), 1);
  const marketJson = JSON.parse(marketOut.stdout());
  assert.equal(marketJson.ok, false);
  assert.ok(marketJson.errors.some((issue) => issue.code === "unknown-slot" && issue.path === "fuyu.slots[0]"), JSON.stringify(marketJson.errors));
  assert.ok(marketJson.errors.some((issue) => issue.code === "experimental"), JSON.stringify(marketJson.errors));
});

test("check validates service names in provides, replaces and inject while allowing custom versioned services and seams", async () => {
  const floor = "0.3.15-beta.3";
  const members = CTX_MEMBERS.filter((name) => !Object.hasOwn(INTERFACES, name) || compareVersions(INTERFACES[name].since, floor) <= 0);
  const validCustom = copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.engines.fuyu = `>=${floor}`;
      pkg.fuyu.provides = ["someone.weather/v1", "someone.weather.forecast/v2"];
      pkg.fuyu.replaces = ["lyrics/v1"];
      pkg.fuyu.inject = {
        required: [...members, "translator.engines", "someone.weather/v1"],
        optional: ["reminders/v1", "clipboard.actions"],
      };
    });
  });
  const validResult = await check(validCustom);
  assert.equal(validResult.ok, true, JSON.stringify(validResult.errors));

  const badServices = copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.fuyu.provides = ["weather"];
      pkg.fuyu.replaces = ["Translator/v1"];
      pkg.fuyu.inject = {
        required: ["clients", "timers/v0"],
        optional: ["translator.engine"],
      };
    });
  });
  const badResult = await check(badServices);
  assert.equal(badResult.ok, false);
  const serviceErrors = badResult.errors.filter((issue) => issue.code === "service-name").map((issue) => issue.path);
  assert.deepEqual(serviceErrors, [
    "fuyu.provides[0]",
    "fuyu.replaces[0]",
    "fuyu.inject.required[1]",
    "fuyu.inject.optional[0]",
  ]);

  const otherScope = copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.fuyu.provides = ["weather/v1", "lyrics/v1", "someone.weather/v1"];
      pkg.fuyu.replaces = ["lyrics/v1"];
    });
  });
  const scopeResult = await check(otherScope);
  assert.equal(scopeResult.ok, false);
  const scopeErrors = scopeResult.errors.filter((issue) => issue.code === "service-scope");
  assert.deepEqual(scopeErrors.map((issue) => issue.path), ["fuyu.provides[0]"]);
  assert.match(scopeErrors[0].message, /someone\.<name>\/v1/);
  assert.deepEqual(scopeResult.errors.filter((issue) => issue.code === "service-name"), []);
});

test("review prints Markdown or JSON and exits 1 only on red", async () => {
  const fixture = (version) => join(REVIEW_FIXTURES, `weather-${version}`);
  const markdown = capture(tempDir());
  assert.equal(await run(["review", fixture("1.0.0"), fixture("1.1.0")], markdown.io), 0);
  assert.match(markdown.stdout(), /^## 插件审核：🟡/);
  const json = capture(tempDir());
  assert.equal(await run(["review", "-", fixture("1.0.1"), "--format", "json", "--markdown", "report.md"], json.io), 0);
  assert.equal(JSON.parse(json.stdout()).firstRelease, true);
  assert.ok(existsSync(join(json.io.cwd, "report.md")));
  const usage = capture(tempDir());
  assert.equal(await run(["review", fixture("1.0.0")], usage.io), 2);
});

test("dev builds the plugin, registers source: dev in plugins.yml, rebuilds on change and cleans up", async () => {
  const dir = copyFixture();
  const dataDir = tempDir();
  const out = capture(dir);
  assert.equal(await run(["dev", "--once", "--data-dir", dataDir], out.io), 0, out.stderr());
  assert.match(out.stdout(), /dev @someone\/fuyu-hello/);
  const yml = readFileSync(join(dataDir, "plugins.yml"), "utf8");
  assert.match(yml, /- id: "@someone\/fuyu-hello"/);
  assert.match(yml, /source: dev/);

  let rebuilt = 0;
  const session = await dev(dir, {
    dataDir,
    debounceMs: 20,
    onRebuild: () => {
      rebuilt += 1;
    },
  });
  await session.rebuild();
  assert.equal(rebuilt, 1);
  await session.close({ clean: true });
  assert.equal(readFileSync(join(dataDir, "plugins.yml"), "utf8").trim(), "[]");
});

test("plugin-window.view/v1 and the windows inject graduated: check takes them without fuyu.experimental, dev or market, and only hints to drop windows/v1", async () => {
  const usesWindows = (experimental) => copyFixture("hello", (root) => {
    writeFiles(root, {
      "src/island.tsx": readFileSync(join(root, "src/island.tsx"), "utf8").replace("island.dev/v1", "plugin-window.view/v1"),
    });
    editJson(join(root, "package.json"), (pkg) => {
      pkg.fuyu.slots = ["plugin-window.view/v1"];
      pkg.fuyu.inject = { required: ["windows"] };
      pkg.engines.fuyu = ">=0.3.16-beta.2";
      if (experimental) pkg.fuyu.experimental = experimental;
    });
  });
  const bare = await check(usesWindows(null));
  assert.deepEqual(bare.errors, []);
  const market = await check(usesWindows(null), { allowExperimental: false });
  assert.deepEqual(market.errors.filter((issue) => issue.code === "experimental"), [], "the market takes a plugin that opens its own window");
  const listed = await check(usesWindows(["windows/v1"]));
  assert.deepEqual(listed.errors, []);
  assert.deepEqual(listed.warnings.filter((issue) => issue.code === "not-experimental").map((issue) => issue.path), ["fuyu.experimental[0]"]);
});

test("system-context/v1 graduated: check takes a plugin that injects it without fuyu.experimental, dev or market, and only hints to drop a listed name", async () => {
  const declare = (experimental) => copyFixture("hello", (root) => {
    editJson(join(root, "package.json"), (pkg) => {
      pkg.fuyu.inject = { optional: ["system-context/v1"] };
      if (experimental) pkg.fuyu.experimental = experimental;
    });
  });
  const bare = await check(declare(null));
  assert.deepEqual(bare.errors, []);
  const market = await check(declare(null), { allowExperimental: false });
  assert.deepEqual(market.errors.filter((issue) => issue.code === "experimental"), [], "the market takes a plugin that injects it");
  const listed = await check(declare(["system-context/v1"]));
  assert.deepEqual(listed.errors, []);
  assert.deepEqual(listed.warnings.filter((issue) => issue.code === "not-experimental").map((issue) => issue.path), ["fuyu.experimental[0]"]);
});
