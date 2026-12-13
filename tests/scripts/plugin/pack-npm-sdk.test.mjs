import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { APP_ENGINE } from "../../../packages/plugin-manifest/src/app/engines.mjs";
import { packNpmSdk } from "../../../scripts/plugins-v3/pack-npm-sdk.mjs";

const REPO_ROOT = fileURLToPath(new URL("../../..", import.meta.url));
const CREATE_PKG_MODULES = join(REPO_ROOT, "packages", "create-plugin", "node_modules");
const CLI_PKG_MODULES = join(REPO_ROOT, "packages", "plugin-cli", "node_modules");
const BASE_PKG_MODULES = join(REPO_ROOT, "packages", "plugin-base", "node_modules");

const scratch = mkdtempSync(join(tmpdir(), "fuyu-npm-sdk-e2e-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function linkDir(source, target) {
  mkdirSync(dirname(target), { recursive: true });
  symlinkSync(realpathSync(source), target, "junction");
}

function runNode(cwd, script, args = [], env = {}) {
  const res = spawnSync(process.execPath, [script, ...args], { cwd, encoding: "utf8", env: { ...process.env, ...env } });
  return { status: res.status, stdout: res.stdout, stderr: res.stderr, output: `${res.stdout}${res.stderr}` };
}

const SDK_TYPE_PROBE = `import {
  Service,
  build,
  check,
  defineService,
  isServiceDefinition,
  pack,
  type Context,
  type HostContext,
  type WindowContext,
} from "fuyu-plugin";
import { startHost, type HostContext as HostOnlyContext } from "fuyu-plugin/host";
import { HostCallError, usePluginLocale, type WindowContext as UiWindowContext } from "fuyu-plugin/ui";
import { assert as check2, createTestHost, json, test as testCase, type TestHost } from "fuyu-plugin/testing";
import { SLOTS, SLOT_THEME } from "fuyu-plugin/protocol";
import { VIEW_PROTOCOL_VERSION, adaptViewForSurface, createViewDocument, metricBlock, validateViewDocument, type ViewDocument } from "fuyu-plugin/view";
import fuyuEslint from "fuyu-plugin/eslint";
import {
  commandsV1,
  marketV1,
  pluginConfigV1,
  timersV1,
  todosV1,
} from "fuyu-plugin/services";

const customV1 = defineService<{ ping(x: { ok: boolean }): { pong: boolean } }>("custom.demo/v1", {
  methods: { ping: true },
});

export function verifySplitContexts(hostCtx: HostContext, hostCtx2: HostOnlyContext, winCtx: WindowContext, winCtx2: UiWindowContext) {
  const dir: string = hostCtx.dataDir;
  const opened: Promise<void> = hostCtx2.island.open();
  const locale = usePluginLocale(winCtx);
  const err = new HostCallError("not-ready", "host disconnected");
  const collapsed = winCtx2.island.collapse();
  const off = winCtx2.slots.add("island.collapsed/v1", {
    id: "chip",
    shown: (context) => Boolean(context),
    width: (context) => (context ? 64 : 48),
    component: () => null,
  });
  const viewDoc: ViewDocument = createViewDocument(metricBlock({ value: "42", label: "Ready" }));
  const viewCheck = validateViewDocument(viewDoc);
  const viewTray = adaptViewForSurface(viewDoc, "tray");
  return { dir, opened, locale, errCode: err.code, collapsed, off, viewProtocol: VIEW_PROTOCOL_VERSION, viewOk: viewCheck.ok, viewTray };
}

export function verifyTypes(ctx: Context) {
  const dir: string = ctx.dataDir;
  const off1 = ctx.setTimeout(() => {}, 100);
  const off2 = ctx.setInterval(() => {}, 1000);
  const slept: Promise<void> = ctx.sleep(10);
  const timerClient = ctx.services.get(timersV1);
  const todoClient = ctx.services.get(todosV1);
  const cmdClient = ctx.services.get(commandsV1);
  const cfgClient = ctx.services.get(pluginConfigV1);
  const marketClient = ctx.services.get(marketV1);
  const customClient = ctx.services.get(customV1);
  ctx.clients.publish("tick", { dir });
  ctx.commands.register("ping", () => ({ ok: true }));
  const cfg = ctx.config.get<{ count: number }>();
  const fetched = ctx.http.fetch("https://example.com");
  const wins = ctx.windows.list();
  const hostCall = ctx.host.call("list");
  const hostOff = ctx.host.on("timers", () => {});
  const slotOff = ctx.slots.add("island.page/v1", { id: "x", component: () => null });
  return {
    Service,
    build,
    check,
    pack,
    isServiceDefinition,
    startHost,
    check2,
    createTestHost,
    json,
    testCase,
    probeHost: (host: TestHost) => host.expectNotified({ title: /done/ }).body,
    SLOTS,
    SLOT_THEME,
    lintRules: fuyuEslint.configs.recommended.map((config) => Object.keys(config.rules)),
    off1,
    off2,
    slept,
    timerClient,
    todoClient,
    cmdClient,
    cfgClient,
    marketClient,
    customClient,
    cfg,
    fetched,
    wins,
    hostCall,
    hostOff,
    slotOff,
  };
}
`;

const TIMERS_PROVIDER_STUB = `export const name = "timers-stub";
export function apply(ctx) {
  const timersV1 = {
    name: "timers/v1",
    methods: { list: {}, start: {}, pause: {}, resume: {}, extend: {}, remove: {}, dismissRinging: {} },
    events: { changed: {}, due: {} },
  };
  ctx.services.provide(timersV1, {
    list: () => ({ timers: [], at: Date.now() }),
    start: () => ({ timer: null }),
    pause: () => ({}),
    resume: () => ({}),
    extend: () => ({}),
    remove: () => ({ removed: false }),
    dismissRinging: () => ({ removed: 0 }),
  });
}
`;

test("packNpmSdk builds standalone fuyu-plugin and create-fuyu-plugin 2.0.0 that scaffold, typecheck, lint, check, pack and run in tmpdir", async () => {
  const sdkOut = join(scratch, "sdk-out");
  const packed = await packNpmSdk({ outDir: sdkOut, version: "2.0.0" });

  const fuyuRaw = readFileSync(join(packed.fuyuDir, "package.json"), "utf8");
  const createRaw = readFileSync(join(packed.createDir, "package.json"), "utf8");
  assert.doesNotMatch(fuyuRaw, /workspace:/);
  assert.doesNotMatch(createRaw, /workspace:/);

  const fuyuPkg = JSON.parse(fuyuRaw);
  const createPkg = JSON.parse(createRaw);
  assert.equal(fuyuPkg.private, undefined);
  assert.equal(createPkg.private, undefined);
  assert.equal(fuyuPkg.name, "fuyu-plugin");
  assert.equal(createPkg.name, "create-fuyu-plugin");
  assert.equal(fuyuPkg.version, "2.0.0");
  assert.equal(createPkg.version, "2.0.0");
  assert.equal(fuyuPkg.license, "MIT");
  assert.equal(createPkg.license, "MIT");
  assert.deepEqual(fuyuPkg.repository, {
    type: "git",
    url: "git+https://github.com/TixXin/fuyu.git",
    directory: "packages/plugin-cli",
  });
  assert.deepEqual(createPkg.repository, {
    type: "git",
    url: "git+https://github.com/TixXin/fuyu.git",
    directory: "packages/create-plugin",
  });
  assert.deepEqual(Object.keys(fuyuPkg.dependencies).sort(), ["esbuild", "react", "react-dom", "ws"]);
  assert.ok(fuyuPkg.files.includes("LICENSE-lucide"));
  assert.match(readFileSync(join(packed.fuyuDir, "LICENSE-lucide"), "utf8"), /^ISC License\s+Copyright \(c\) \d+ Lucide Icons and Contributors/);
  assert.ok(fuyuPkg.files.includes("docs"));
  const docs = readdirSync(join(packed.fuyuDir, "docs"));
  for (const name of ["services-and-slots.md", "package.md", "cli.md", "screenshots.md", "publish.md", "testing.md"]) assert.ok(docs.includes(name), name);
  for (const name of docs) assert.doesNotMatch(readFileSync(join(packed.fuyuDir, "docs", name), "utf8"), /\]\((?:\.\.\/|\/)/, name);
  assert.equal(createPkg.dependencies, undefined);
  assert.ok(existsSync(join(packed.fuyuDir, "LICENSE")));
  assert.ok(existsSync(join(packed.fuyuDir, "README.md")));
  assert.deepEqual(fuyuPkg.exports["./ui"], { types: "./types/ui.d.mts", default: "./dist/ui.mjs" });
  assert.deepEqual(fuyuPkg.exports["./view"], { types: "./types/view.d.mts", default: "./dist/view.mjs" });
  assert.deepEqual(fuyuPkg.exports["./testing"], { types: "./types/testing.d.mts", default: "./dist/testing.mjs" });
  for (const file of ["dist/ui.mjs", "dist/ui.css", "types/ui.d.mts", "dist/view.mjs", "types/view.d.mts"]) assert.ok(existsSync(join(packed.fuyuDir, file)), file);
  assert.deepEqual(fuyuPkg.exports["./eslint"], { types: "./types/eslint.d.mts", default: "./dist/eslint.mjs" });
  assert.equal(Object.keys(fuyuPkg.dependencies).includes("eslint"), false, "eslint stays the plugin project's own devDependency");
  assert.ok(existsSync(join(packed.createDir, "LICENSE")));
  assert.ok(existsSync(join(packed.createDir, "README.md")));
  const sourceCreatePkg = JSON.parse(readFileSync(join(REPO_ROOT, "packages", "create-plugin", "package.json"), "utf8"));
  const expectedTemplates = sourceCreatePkg.files.filter((entry) => entry === "template" || entry.startsWith("template-"));
  assert.deepEqual(
    [...expectedTemplates].sort(),
    ["template", "template-clipboard-action", "template-command", "template-desktop-widget", "template-search-source"],
  );
  for (const dir of expectedTemplates) {
    assert.ok(createPkg.files.includes(dir), `create-fuyu-plugin package.json files missing ${dir}`);
    assert.ok(existsSync(join(packed.createDir, dir)), `packed create-fuyu-plugin missing ${dir}`);
  }
  const { TEMPLATES, scaffold } = await import(pathToFileURL(join(packed.createDir, "dist", "index.mjs")).href);
  for (const template of TEMPLATES) {
    const out = join(scratch, "templates", template);
    scaffold({ dir: out, owner: "someone", name: `demo-${template}`, template, standalone: true });
    assert.ok(existsSync(join(out, "package.json")), `${template} scaffold wrote package.json`);
    assert.ok(existsSync(join(out, "src")), `${template} scaffold wrote src/`);
  }

  const externalWorkspace = join(scratch, "external-author");
  mkdirSync(externalWorkspace, { recursive: true });
  const createRes = runNode(externalWorkspace, join(packed.createDir, "bin", "create-fuyu-plugin.mjs"), [
    "ext-timer",
    "--yes",
    "--owner",
    "SomeOne",
    "--name",
    "ext-timer",
    "--display-name",
    "Ext Timer",
    "--display-name-zh",
    "外部计时器",
  ]);
  assert.equal(createRes.status, 0, createRes.output);

  const projectDir = join(externalWorkspace, "ext-timer");
  const generatedPkgRaw = readFileSync(join(projectDir, "package.json"), "utf8");
  const generatedPkg = JSON.parse(generatedPkgRaw);
  assert.equal(generatedPkg.devDependencies["fuyu-plugin"], "^2.0.0");
  assert.equal(generatedPkg.engines.fuyu, APP_ENGINE);
  assert.doesNotMatch(generatedPkgRaw, /@fuyu\/|file:/);
  assert.match(readFileSync(join(projectDir, "src", "host.ts"), "utf8"), /from "fuyu-plugin"/);
  assert.match(readFileSync(join(projectDir, "src", "host.ts"), "utf8"), /from "fuyu-plugin\/services"/);
  assert.match(readFileSync(join(projectDir, "src", "island.tsx"), "utf8"), /from "fuyu-plugin"/);
  assert.match(readFileSync(join(projectDir, "shots", "sample.ts"), "utf8"), /from "fuyu-plugin"/);
  const agents = readFileSync(join(projectDir, "AGENTS.md"), "utf8");
  assert.match(agents, /`node_modules\/fuyu-plugin\/docs\/`/);
  assert.match(agents, /from `fuyu-plugin\/services`/);
  for (const name of agents.match(/`[a-z-]+\.md`/g).map((quoted) => quoted.slice(1, -1)).filter((name) => name !== "AGENTS.md")) assert.ok(docs.includes(name), name);

  cpSync(packed.fuyuDir, join(projectDir, "node_modules", "fuyu-plugin"), { recursive: true });
  linkDir(join(CLI_PKG_MODULES, "esbuild"), join(projectDir, "node_modules", "esbuild"));
  linkDir(join(BASE_PKG_MODULES, "ws"), join(projectDir, "node_modules", "ws"));
  for (const tool of ["@types/react", "eslint", "typescript", "typescript-eslint"]) {
    linkDir(join(CREATE_PKG_MODULES, tool), join(projectDir, "node_modules", tool));
  }

  const probeFile = join(projectDir, "src", "sdkTypesProbe.ts");
  const nodeNextConfig = join(projectDir, "tsconfig.nodenext.json");
  writeFileSync(probeFile, SDK_TYPE_PROBE);
  writeFileSync(
    nodeNextConfig,
    JSON.stringify({
      compilerOptions: {
        target: "ES2022",
        lib: ["ES2022", "DOM"],
        module: "NodeNext",
        moduleResolution: "NodeNext",
        strict: true,
        noEmit: true,
        skipLibCheck: false,
        types: [],
      },
      files: ["src/sdkTypesProbe.ts"],
    }),
  );
  const tscProbe = runNode(projectDir, join(projectDir, "node_modules", "typescript", "bin", "tsc"), ["-p", ".", "--noEmit", "--skipLibCheck", "false"]);
  const tscNodeNext = runNode(projectDir, join(projectDir, "node_modules", "typescript", "bin", "tsc"), ["-p", "tsconfig.nodenext.json"]);
  unlinkSync(probeFile);
  unlinkSync(nodeNextConfig);
  assert.equal(tscProbe.status, 0, tscProbe.output);
  assert.equal(tscNodeNext.status, 0, tscNodeNext.output);

  const tscRes = runNode(projectDir, join(projectDir, "node_modules", "typescript", "bin", "tsc"), ["-p", ".", "--noEmit"]);
  assert.equal(tscRes.status, 0, tscRes.output);

  const eslintRes = runNode(projectDir, join(projectDir, "node_modules", "eslint", "bin", "eslint.js"), ["."]);
  assert.equal(eslintRes.status, 0, eslintRes.output);
  const leak = join(projectDir, "src", "leak.ts");
  writeFileSync(leak, "export const leak = setTimeout(() => {}, 1000);\n");
  const leakRes = runNode(projectDir, join(projectDir, "node_modules", "eslint", "bin", "eslint.js"), ["."]);
  unlinkSync(leak);
  assert.equal(leakRes.status, 1, leakRes.output);
  assert.match(leakRes.output, /fuyu\/no-unmanaged-timer/);
  assert.ok(existsSync(join(projectDir, ".github", "workflows", "ci.yml")), "the packed template keeps .github/");

  const cliBin = join(projectDir, "node_modules", "fuyu-plugin", "bin", "fuyu-plugin.mjs");
  const versionRes = runNode(projectDir, cliBin, ["version"]);
  assert.equal(versionRes.status, 0, versionRes.output);
  assert.equal(versionRes.stdout.trim(), "2.0.0");

  const checkRes = runNode(projectDir, cliBin, ["check", "--market"]);
  assert.equal(checkRes.status, 0, checkRes.output);
  assert.equal(readFileSync(join(projectDir, "AGENTS.md"), "utf8"), agents, "the packed check finds the block create-fuyu-plugin wrote current");
  assert.match(checkRes.output, /\n {2}docs: https:\/\/tixxin\.github\.io\/Fuyu\/errors#listingscreenshots\n/);

  const upgradeFresh = runNode(projectDir, cliBin, ["upgrade", "--dry-run"]);
  assert.equal(upgradeFresh.status, 0, upgradeFresh.output);
  assert.match(upgradeFresh.stdout, /is up to date with fuyu-plugin 2\.0\.0/, "a project the same SDK scaffolded needs nothing");
  const projectPkg = join(projectDir, "package.json");
  const freshPkg = readFileSync(projectPkg, "utf8");
  writeFileSync(projectPkg, JSON.stringify({ ...generatedPkg, engines: { fuyu: ">=99.0.0" }, devDependencies: { ...generatedPkg.devDependencies, "fuyu-plugin": "^1.0.0" } }, null, 2));
  const upgradeOld = runNode(projectDir, cliBin, ["upgrade", "--dry-run"]);
  writeFileSync(projectPkg, freshPkg);
  assert.equal(upgradeOld.status, 0, upgradeOld.output);
  assert.match(upgradeOld.stdout, /devDependencies\.fuyu-plugin "\^1\.0\.0" -> "\^2\.0\.0" \(sdk\)/);
  assert.ok(upgradeOld.stdout.includes(`engines.fuyu ">=99.0.0" -> "${APP_ENGINE}"`), upgradeOld.stdout);

  const testRes = runNode(projectDir, cliBin, ["test"]);
  assert.equal(testRes.status, 0, testRes.output);
  assert.match(testRes.stdout, /✔ while a timer runs the windows get it every second/);

  const packRes = runNode(projectDir, cliBin, ["pack"]);
  assert.equal(packRes.status, 0, packRes.output);
  assert.ok(existsSync(join(projectDir, "build", "someone-ext-timer-0.1.0.fuyu")));
  const builtManifest = JSON.parse(readFileSync(join(projectDir, "build", "package", "package.json"), "utf8"));
  assert.equal(builtManifest.fuyu.builtWith, "2.0.0");

  const iconRes = runNode(projectDir, cliBin, ["icon", "--glyph", "rocket", "--color", "#c76be0", "--out", "build/icon-probe.svg"]);
  assert.equal(iconRes.status, 0, iconRes.output);
  assert.match(readFileSync(join(projectDir, "build", "icon-probe.svg"), "utf8"), /stroke="#c76be0"[^>]*><path d="/);

  const previewRes = runNode(projectDir, cliBin, ["preview"]);
  assert.equal(previewRes.status, 0, previewRes.output);
  const previewHtml = readFileSync(join(projectDir, "build", "preview.html"), "utf8");
  assert.ok(previewHtml.includes(".market-card {") && previewHtml.includes('<button class="market-card__name"'), "the preview carries the market styles and the card");

  const noBrowser = { CHROME_PATH: join(scratch, "no-such-browser") };
  const shotsBare = runNode(projectDir, cliBin, ["shots"], noBrowser);
  assert.equal(shotsBare.status, 1);
  assert.match(shotsBare.output, /needs react and react-dom/);
  for (const dep of ["react", "react-dom"]) linkDir(join(REPO_ROOT, "node_modules", dep), join(projectDir, "node_modules", "fuyu-plugin", "node_modules", dep));
  const packedUi = await import(pathToFileURL(join(projectDir, "node_modules", "fuyu-plugin", "dist", "ui.mjs")).href);
  assert.equal(typeof packedUi.usePluginLocale, "function");
  assert.equal(typeof packedUi.HostCallError, "function");
  assert.equal(new packedUi.HostCallError("not-ready", "away").code, "not-ready");
  const shotsOwn = runNode(projectDir, cliBin, ["shots"], noBrowser);
  assert.equal(shotsOwn.status, 1);
  assert.match(shotsOwn.output, /CHROME_PATH points to .*no-such-browser/, shotsOwn.output);
  const islandFile = join(projectDir, "src", "island.tsx");
  const islandSource = readFileSync(islandFile, "utf8");
  writeFileSync(islandFile, `import { Button as ProbeButton } from "fuyu-plugin/ui";\n(globalThis as any).probeUi = ProbeButton;\n${islandSource}`);
  const previewUi = runNode(projectDir, cliBin, ["preview"]);
  writeFileSync(islandFile, islandSource);
  assert.equal(previewUi.status, 0, previewUi.output);
  assert.match(readFileSync(join(projectDir, "build", "preview.html"), "utf8"), /fuyu-ui-button/, "the preview bundles the UI kit from the packed dist");

  const hostDir = join(scratch, "host-data");
  mkdirSync(hostDir, { recursive: true });
  const devRes = runNode(projectDir, cliBin, ["dev", "--once", "--data-dir", hostDir]);
  assert.equal(devRes.status, 0, devRes.output);

  writeFileSync(join(hostDir, "timers-stub.mjs"), TIMERS_PROVIDER_STUB);
  const existingYml = readFileSync(join(hostDir, "plugins.yml"), "utf8");
  writeFileSync(join(hostDir, "plugins.yml"), `- id: timers-stub\n  name: ./timers-stub.mjs\n${existingYml}`);

  const { startHost } = await import(pathToFileURL(join(projectDir, "node_modules", "fuyu-plugin", "dist", "host.mjs")).href);
  const host = await startHost({ dir: hostDir });
  try {
    await host.settle();
    const status = host.status().find((entry) => entry.id === "@someone/ext-timer");
    assert.equal(status?.state, "running", JSON.stringify(host.status(), null, 2));
    const listed = await host.ctx.clients.call("@someone/ext-timer", "list", null, "island");
    assert.deepEqual(listed.timers, []);
  } finally {
    await host.stop();
  }

  const bareDir = join(scratch, "bare-market-checkout");
  cpSync(projectDir, bareDir, {
    recursive: true,
    filter: (src) => !src.includes(`${join(projectDir, "node_modules")}`) && !src.includes(`${join(projectDir, "build")}`),
  });
  linkDir(join(CLI_PKG_MODULES, "esbuild"), join(packed.fuyuDir, "node_modules", "esbuild"));
  const bareCheck = runNode(bareDir, join(packed.fuyuDir, "bin", "fuyu-plugin.mjs"), ["check", "--market"]);
  assert.equal(bareCheck.status, 0, bareCheck.output);

  const fuyuVersion = JSON.parse(readFileSync(join(REPO_ROOT, "package.json"), "utf8")).version;
  const barePkg = join(bareDir, "package.json");
  writeFileSync(barePkg, JSON.stringify({ ...JSON.parse(readFileSync(barePkg, "utf8")), engines: { fuyu: `>${fuyuVersion}` } }));
  const tooNew = runNode(bareDir, join(packed.fuyuDir, "bin", "fuyu-plugin.mjs"), ["check", "--json"]);
  assert.equal(tooNew.status, 1, tooNew.output);
  const engines = JSON.parse(tooNew.stdout).errors.filter((issue) => issue.code === "engines");
  assert.equal(engines.length, 1, tooNew.stdout);
  assert.ok(engines[0].message.includes(`Fuyu ${fuyuVersion}`), engines[0].message);
});
