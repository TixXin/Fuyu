import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { APP_ENGINE } from "../../../packages/plugin-manifest/src/app/engines.mjs";
import { packNpmSdk } from "../../../scripts/plugins-v3/pack-npm-sdk.mjs";
import { RENDER_SLOT_TEST, SDK_TYPE_PROBE, TIMERS_PROVIDER_STUB } from "./pack-npm-sdk-fixtures.mjs";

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

function linkReact(modules) {
  for (const dep of ["react", "react-dom"]) if (!existsSync(join(modules, dep))) linkDir(join(REPO_ROOT, "node_modules", dep), join(modules, dep));
}

function runNode(cwd, script, args = [], env = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [script, ...args], {
      cwd,
      env: { ...process.env, ...env },
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => {
      stdout += chunk;
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk;
    });
    child.on("error", reject);
    child.on("close", (status) => {
      resolve({ status, stdout, stderr, output: `${stdout}${stderr}` });
    });
  });
}

let packed;
let projectDir;
let bareDir;
let cliBin;
let docs;
let agents;
let generatedPkg;

before(async () => {
  const sdkOut = join(scratch, "sdk-out");
  packed = await packNpmSdk({ outDir: sdkOut, version: "2.0.0" });
  docs = readdirSync(join(packed.fuyuDir, "docs"));

  const externalWorkspace = join(scratch, "external-author");
  mkdirSync(externalWorkspace, { recursive: true });
  const createRes = await runNode(externalWorkspace, join(packed.createDir, "bin", "create-fuyu-plugin.mjs"), [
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

  projectDir = join(externalWorkspace, "ext-timer");
  bareDir = join(scratch, "bare-market-checkout");
  cpSync(projectDir, bareDir, { recursive: true });

  generatedPkg = JSON.parse(readFileSync(join(projectDir, "package.json"), "utf8"));
  agents = readFileSync(join(projectDir, "AGENTS.md"), "utf8");

  cpSync(packed.fuyuDir, join(projectDir, "node_modules", "fuyu-plugin"), { recursive: true });
  linkDir(join(CLI_PKG_MODULES, "esbuild"), join(projectDir, "node_modules", "esbuild"));
  linkDir(join(BASE_PKG_MODULES, "ws"), join(projectDir, "node_modules", "ws"));
  for (const tool of ["@types/react", "eslint", "typescript", "typescript-eslint"]) {
    linkDir(join(CREATE_PKG_MODULES, tool), join(projectDir, "node_modules", tool));
  }
  linkDir(join(CLI_PKG_MODULES, "esbuild"), join(packed.fuyuDir, "node_modules", "esbuild"));
  cliBin = join(projectDir, "node_modules", "fuyu-plugin", "bin", "fuyu-plugin.mjs");
});

test("packNpmSdk writes standalone manifests, docs, exports, and all scaffold templates", async () => {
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

  const generatedPkgRaw = readFileSync(join(projectDir, "package.json"), "utf8");
  assert.equal(generatedPkg.devDependencies["fuyu-plugin"], "^2.0.0");
  assert.equal(generatedPkg.engines.fuyu, APP_ENGINE);
  assert.doesNotMatch(generatedPkgRaw, /@fuyu\/|file:/);
  assert.match(readFileSync(join(projectDir, "src", "host.ts"), "utf8"), /from "fuyu-plugin"/);
  assert.match(readFileSync(join(projectDir, "src", "host.ts"), "utf8"), /from "fuyu-plugin\/services"/);
  assert.match(readFileSync(join(projectDir, "src", "island.tsx"), "utf8"), /from "fuyu-plugin"/);
  assert.match(readFileSync(join(projectDir, "shots", "sample.ts"), "utf8"), /from "fuyu-plugin"/);
  assert.match(agents, /`node_modules\/fuyu-plugin\/docs\/`/);
  assert.match(agents, /from `fuyu-plugin\/services`/);
  for (const name of agents.match(/`[a-z-]+\.md`/g).map((quoted) => quoted.slice(1, -1)).filter((name) => name !== "AGENTS.md")) assert.ok(docs.includes(name), name);
  assert.ok(existsSync(join(projectDir, ".github", "workflows", "ci.yml")), "the packed template keeps .github/");
});

test("scaffolded project passes default, strict SDK probe, and NodeNext typecheck", async () => {
  const probeDir = join(projectDir, "build", "probe");
  mkdirSync(probeDir, { recursive: true });
  const probeFile = join(probeDir, "sdkTypesProbe.ts");
  const probeConfig = join(probeDir, "tsconfig.probe.json");
  const nodeNextConfig = join(probeDir, "tsconfig.nodenext.json");
  writeFileSync(probeFile, SDK_TYPE_PROBE);
  writeFileSync(
    probeConfig,
    JSON.stringify({
      extends: "../../tsconfig.json",
      compilerOptions: { skipLibCheck: false },
      include: ["../../src", "../../shots", "../../tests", "./sdkTypesProbe.ts"],
    }),
  );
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
      files: ["./sdkTypesProbe.ts"],
    }),
  );

  const tscBin = join(projectDir, "node_modules", "typescript", "bin", "tsc");
  let tscRes;
  let tscProbe;
  let tscNodeNext;
  try {
    [tscRes, tscProbe, tscNodeNext] = await Promise.all([
      runNode(projectDir, tscBin, ["-p", ".", "--noEmit"]),
      runNode(projectDir, tscBin, ["-p", probeConfig]),
      runNode(projectDir, tscBin, ["-p", nodeNextConfig]),
    ]);
  } finally {
    rmSync(probeDir, { recursive: true, force: true });
  }
  assert.equal(tscRes.status, 0, tscRes.output);
  assert.equal(tscProbe.status, 0, tscProbe.output);
  assert.equal(tscNodeNext.status, 0, tscNodeNext.output);
});

test("scaffolded project passes eslint and catches unmanaged timers", async () => {
  const eslintBin = join(projectDir, "node_modules", "eslint", "bin", "eslint.js");
  const eslintRes = await runNode(projectDir, eslintBin, ["."]);
  assert.equal(eslintRes.status, 0, eslintRes.output);

  const leak = join(projectDir, "src", "leak.ts");
  writeFileSync(leak, "export const leak = setTimeout(() => {}, 1000);\n");
  let leakRes;
  try {
    leakRes = await runNode(projectDir, eslintBin, ["src/leak.ts"]);
  } finally {
    unlinkSync(leak);
  }
  assert.equal(leakRes.status, 1, leakRes.output);
  assert.match(leakRes.output, /fuyu\/no-unmanaged-timer/);
});

test("packed CLI version, check, upgrade, icon, shots guard and bare-checkout checks work", async () => {
  const noBrowser = { CHROME_PATH: join(scratch, "no-such-browser") };
  const packedBin = join(packed.fuyuDir, "bin", "fuyu-plugin.mjs");
  const [versionRes, checkRes, upgradeFresh, iconRes, shotsBare, bareCheck] = await Promise.all([
    runNode(projectDir, cliBin, ["version"]),
    runNode(projectDir, cliBin, ["check", "--market"]),
    runNode(projectDir, cliBin, ["upgrade", "--dry-run"]),
    runNode(projectDir, cliBin, ["icon", "--glyph", "rocket", "--color", "#c76be0", "--out", "build/icon-probe.svg"]),
    runNode(projectDir, cliBin, ["shots"], noBrowser),
    runNode(bareDir, packedBin, ["check", "--market"]),
  ]);
  assert.equal(versionRes.status, 0, versionRes.output);
  assert.equal(versionRes.stdout.trim(), "2.0.0");
  assert.equal(checkRes.status, 0, checkRes.output);
  assert.equal(readFileSync(join(projectDir, "AGENTS.md"), "utf8"), agents, "the packed check finds the block create-fuyu-plugin wrote current");
  assert.match(checkRes.output, /\n {2}docs: https:\/\/tixxin\.github\.io\/Fuyu\/errors#listingscreenshots\n/);
  assert.equal(upgradeFresh.status, 0, upgradeFresh.output);
  assert.match(upgradeFresh.stdout, /is up to date with fuyu-plugin 2\.0\.0/, "a project the same SDK scaffolded needs nothing");
  assert.equal(iconRes.status, 0, iconRes.output);
  assert.match(readFileSync(join(projectDir, "build", "icon-probe.svg"), "utf8"), /stroke="#c76be0"[^>]*><path d="/);
  assert.equal(shotsBare.status, 1);
  assert.match(shotsBare.output, /needs react and react-dom/);
  assert.equal(bareCheck.status, 0, bareCheck.output);

  const projectPkg = join(projectDir, "package.json");
  const freshPkg = readFileSync(projectPkg, "utf8");
  const fuyuVersion = JSON.parse(readFileSync(join(REPO_ROOT, "package.json"), "utf8")).version;
  const barePkg = join(bareDir, "package.json");
  writeFileSync(projectPkg, JSON.stringify({ ...generatedPkg, engines: { fuyu: ">=99.0.0" }, devDependencies: { ...generatedPkg.devDependencies, "fuyu-plugin": "^1.0.0" } }, null, 2));
  writeFileSync(barePkg, JSON.stringify({ ...JSON.parse(readFileSync(barePkg, "utf8")), engines: { fuyu: `>${fuyuVersion}` } }));
  let upgradeOld;
  let tooNew;
  try {
    [upgradeOld, tooNew] = await Promise.all([
      runNode(projectDir, cliBin, ["upgrade", "--dry-run"]),
      runNode(bareDir, packedBin, ["check", "--json"]),
    ]);
  } finally {
    writeFileSync(projectPkg, freshPkg);
  }
  assert.equal(upgradeOld.status, 0, upgradeOld.output);
  assert.match(upgradeOld.stdout, /devDependencies\.fuyu-plugin "\^1\.0\.0" -> "\^2\.0\.0" \(sdk\)/);
  assert.ok(upgradeOld.stdout.includes(`engines.fuyu ">=99.0.0" -> "${APP_ENGINE}"`), upgradeOld.stdout);
  assert.equal(tooNew.status, 1, tooNew.output);
  const engines = JSON.parse(tooNew.stdout).errors.filter((issue) => issue.code === "engines");
  assert.equal(engines.length, 1, tooNew.stdout);
  assert.ok(engines[0].message.includes(`Fuyu ${fuyuVersion}`), engines[0].message);
});

test("packed CLI pack and preview emit a valid .fuyu archive and preview page", async () => {
  const [packRes, previewRes] = await Promise.all([
    runNode(projectDir, cliBin, ["pack"]),
    runNode(projectDir, cliBin, ["preview"]),
  ]);
  assert.equal(packRes.status, 0, packRes.output);
  assert.ok(existsSync(join(projectDir, "build", "someone-ext-timer-0.1.0.fuyu")));
  const builtManifest = JSON.parse(readFileSync(join(projectDir, "build", "package", "package.json"), "utf8"));
  assert.equal(builtManifest.fuyu.builtWith, "2.0.0");
  assert.equal(previewRes.status, 0, previewRes.output);
  const previewHtml = readFileSync(join(projectDir, "build", "preview.html"), "utf8");
  assert.ok(previewHtml.includes(".market-card {") && previewHtml.includes('<button class="market-card__name"'), "the preview carries the market styles and the card");
});

test("packed CLI test builds and runs the scaffolded plugin test suite", async () => {
  linkReact(join(projectDir, "node_modules", "fuyu-plugin", "node_modules"));
  const testRes = await runNode(projectDir, cliBin, ["test"]);
  assert.equal(testRes.status, 0, testRes.output);
  assert.match(testRes.stdout, /✔ while a timer runs the windows get it every second/);
});

test("packed fuyu-plugin/ui works in shots and preview after linking react", async () => {
  const noBrowser = { CHROME_PATH: join(scratch, "no-such-browser") };
  linkReact(join(projectDir, "node_modules", "fuyu-plugin", "node_modules"));
  const packedUi = await import(pathToFileURL(join(projectDir, "node_modules", "fuyu-plugin", "dist", "ui.mjs")).href);
  assert.equal(typeof packedUi.usePluginLocale, "function");
  assert.equal(typeof packedUi.HostCallError, "function");
  assert.equal(new packedUi.HostCallError("not-ready", "away").code, "not-ready");

  const islandFile = join(projectDir, "src", "island.tsx");
  const islandSource = readFileSync(islandFile, "utf8");
  writeFileSync(islandFile, `import { Button as ProbeButton } from "fuyu-plugin/ui";\n(globalThis as any).probeUi = ProbeButton;\n${islandSource}`);
  let shotsOwn;
  let previewUi;
  try {
    [shotsOwn, previewUi] = await Promise.all([
      runNode(projectDir, cliBin, ["shots"], noBrowser),
      runNode(projectDir, cliBin, ["preview"]),
    ]);
  } finally {
    writeFileSync(islandFile, islandSource);
  }
  assert.equal(shotsOwn.status, 1);
  assert.match(shotsOwn.output, /CHROME_PATH points to .*no-such-browser/, shotsOwn.output);
  assert.equal(previewUi.status, 0, previewUi.output);
  assert.match(readFileSync(join(projectDir, "build", "preview.html"), "utf8"), /fuyu-ui-button/, "the preview bundles the UI kit from the packed dist");
});

test("packed renderSlot draws a window component that uses hooks", async () => {
  const modules = join(projectDir, "node_modules");
  linkReact(modules);
  linkDir(join(BASE_PKG_MODULES, "jsdom"), join(modules, "jsdom"));
  const file = join(projectDir, "tests", "render.test.tsx");
  writeFileSync(file, RENDER_SLOT_TEST);
  let rendered;
  try {
    rendered = await runNode(projectDir, cliBin, ["test", ".", "tests/render.test.tsx"]);
  } finally {
    unlinkSync(file);
  }
  assert.equal(rendered.status, 0, rendered.output);
  assert.match(rendered.stdout, /✔ a click redraws the component/);
});

test("both packed commands name the Node they need when it is too old", async () => {
  const older = `data:text/javascript,${encodeURIComponent('Object.defineProperty(process, "versions", { value: { ...process.versions, node: "20.11.0" } });')}`;
  for (const bin of [cliBin, join(packed.createDir, "bin", "create-fuyu-plugin.mjs")]) {
    const res = await runNode(projectDir, "--import", [older, bin, "--help"]);
    assert.equal(res.status, 1, res.output);
    assert.match(res.stderr, /needs Node 22\.15 or newer, and this is Node 20\.11\.0/);
  }
});

test("packed CLI dev --once builds and packed startHost runs the scaffolded plugin", async () => {
  const hostDir = join(scratch, "host-data");
  mkdirSync(hostDir, { recursive: true });
  const devRes = await runNode(projectDir, cliBin, ["dev", "--once", "--data-dir", hostDir]);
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
});
