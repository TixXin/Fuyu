import assert from "node:assert/strict";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { scaffold } from "../../../packages/create-plugin/src/scaffold.mjs";
import { TEMPLATES } from "../../../packages/create-plugin/src/templates.mjs";
import { APP_INTERFACES } from "../../../packages/plugin-base/src/app/interfaces.mjs";
import { ISSUE_CODES, check, issueDocsUrl, run } from "../../../packages/plugin-cli/src/index.mjs";

const CREATE_PLUGIN_ROOT = fileURLToPath(new URL("../../../packages/create-plugin", import.meta.url));
const HELLO = fileURLToPath(new URL("../../../packages/plugin-cli/test/fixtures/hello", import.meta.url));
const OFFICIAL_ROOT = fileURLToPath(new URL("../../../plugins/v3/official", import.meta.url));
const SEAM_NAMES = Object.entries(APP_INTERFACES)
  .filter(([, item]) => item.kind === "seam")
  .map(([name]) => name)
  .sort();

const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-seam-inject-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let seq = 0;

function makePlugin({ hostCode, inject = { required: ["clients"] }, engines }) {
  const dir = join(scratch, `p-${++seq}`);
  cpSync(HELLO, dir, { recursive: true });
  const pkgPath = join(dir, "package.json");
  const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
  if (engines) pkg.engines.fuyu = engines;
  pkg.fuyu.inject = inject;
  writeFileSync(pkgPath, `${JSON.stringify(pkg, null, 2)}\n`, "utf8");
  writeFileSync(join(dir, "src", "host.ts"), hostCode, "utf8");
  return dir;
}

function captureCli(cwd) {
  const stdout = [];
  const stderr = [];
  return {
    io: {
      cwd,
      env: {},
      stdout: { write: (chunk) => stdout.push(chunk) },
      stderr: { write: (chunk) => stderr.push(chunk) },
    },
    stdout: () => stdout.join(""),
    stderr: () => stderr.join(""),
  };
}

test("check warns without failing when host code calls ctx.inject for undeclared built-in seams", async () => {
  const dir = makePlugin({
    hostCode: [
      'export function apply(ctx: any) {',
      '  ctx.clients.add("island", new URL("./island.js", import.meta.url).href);',
      '  ctx.inject(["search.sources"], (inner: any) => inner.searchSources?.register({ id: "a" }));',
      '  ctx.inject({ "clipboard.actions": { required: false } }, (inner: any) => inner.clipboardActions);',
      '  const fn = ctx.inject;',
      '  fn.call(ctx, ["translator.engines"], (inner: any) => inner.translatorEngines);',
      '}',
      '',
    ].join("\n"),
  });

  const result = await check(dir);
  assert.equal(result.ok, true, JSON.stringify(result.errors));
  assert.deepEqual(result.errors, []);

  const seamWarnings = result.warnings.filter((item) => item.code === "undeclared-seam");
  assert.equal(seamWarnings.length, 3, JSON.stringify(result.warnings));
  for (const expected of ["search.sources", "clipboard.actions", "translator.engines"]) {
    const found = seamWarnings.find((item) => item.message.includes(`"${expected}"`));
    assert.ok(found, `missing warning for ${expected}: ${JSON.stringify(seamWarnings)}`);
    assert.equal(found.file, "src/host.ts");
    assert.match(found.message, /fuyu\.inject\.optional/);
    assert.match(found.message, /fuyu\.inject\.required/);
    assert.match(found.message, /package\.json/);
    assert.equal(found.fix, ISSUE_CODES["undeclared-seam"]);
    assert.equal(found.docs, issueDocsUrl("undeclared-seam"));
  }

  const cli = captureCli(dir);
  assert.equal(await run(["check"], cli.io), 0, cli.stderr());
  assert.match(cli.stderr(), /warning: src\/host\.ts:3: .*search\.sources.*\[undeclared-seam\]/);
});

test("every kind=seam interface in app/interfaces.mjs warns when undeclared, and clears when declared in required or optional", async () => {
  assert.ok(SEAM_NAMES.length >= 9);
  const calls = SEAM_NAMES.map((seam) => `  ctx.inject([${JSON.stringify(seam)}], () => {});`).join("\n");
  const hostCode = `export function apply(ctx: any) {\n  ctx.clients.add("island", new URL("./island.js", import.meta.url).href);\n${calls}\n}\n`;

  const undeclared = await check(makePlugin({ hostCode }));
  assert.equal(undeclared.ok, true);
  assert.deepEqual(undeclared.errors, []);
  const warnedSeams = undeclared.warnings
    .filter((item) => item.code === "undeclared-seam")
    .map((item) => SEAM_NAMES.find((seam) => item.message.includes(`"${seam}"`)))
    .filter(Boolean)
    .sort();
  assert.deepEqual(warnedSeams, SEAM_NAMES);

  const half = Math.ceil(SEAM_NAMES.length / 2);
  const declared = await check(
    makePlugin({
      hostCode,
      engines: ">=0.3.17-beta.2",
      inject: {
        required: ["clients", ...SEAM_NAMES.slice(0, half)],
        optional: SEAM_NAMES.slice(half),
      },
    }),
  );
  assert.equal(declared.ok, true);
  assert.deepEqual(
    declared.warnings.filter((item) => item.code === "undeclared-seam"),
    [],
  );
});

test("comments, plain strings, and non-seam ctx.inject calls do not trigger undeclared-seam warnings", async () => {
  const dir = makePlugin({
    hostCode: [
      "export function apply(ctx: any) {",
      '  ctx.clients.add("island", new URL("./island.js", import.meta.url).href);',
      '  const doc = "ctx.inject([\\"search.sources\\"], () => {})";',
      '  const tpl = `example: ctx.inject(["clipboard.actions"], fn)`;',
      '  ctx.inject(["http"], () => doc + tpl);',
      '  ctx.inject(["timers/v1"], () => {});',
      "}",
      "",
    ].join("\n"),
  });
  const lineComment = `${"/"}${"/"} ctx.inject(["search.sources"], () => {})`;
  const blockComment = `${"/"}${"*"} ctx.inject(["lyrics.sources"], () => {}) ${"*"}${"/"}`;
  const withComments = `${readFileSync(join(dir, "src", "host.ts"), "utf8")}${lineComment}\n${blockComment}\n`;
  writeFileSync(join(dir, "src", "host.ts"), withComments, "utf8");

  const result = await check(dir);
  assert.equal(result.ok, true);
  assert.deepEqual(
    result.warnings.filter((item) => item.code === "undeclared-seam"),
    [],
  );
});

const noUndeclaredSeams = (result) => assert.deepEqual(result.warnings.filter((item) => item.code === "undeclared-seam"), []);
const officialPlugins = readdirSync(OFFICIAL_ROOT, { withFileTypes: true })
  .filter((entry) => entry.isDirectory() && existsSync(join(OFFICIAL_ROOT, entry.name, "package.json")))
  .map((entry) => entry.name)
  .sort();

test("there are official plugins and templates to check", () => {
  assert.ok(officialPlugins.length > 0 && TEMPLATES.length > 0);
});

for (const name of officialPlugins) {
  test(`the official plugin ${name} emits no undeclared-seam warning`, async () => {
    noUndeclaredSeams(await check(join(OFFICIAL_ROOT, name), { official: true, allowExperimental: true }));
  });
}

for (const template of TEMPLATES) {
  test(`the ${template} template emits no undeclared-seam warning`, async () => {
    const dir = join(scratch, `tpl-${template}`, "project");
    scaffold({
      dir,
      owner: "someone",
      name: `tpl-${template}`,
      displayName: "Demo",
      displayNameZh: "示例",
      template,
    });
    const { devDependencies } = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    for (const [name, spec] of Object.entries(devDependencies)) {
      const source = spec.startsWith("file:") ? spec.slice("file:".length) : join(CREATE_PLUGIN_ROOT, "node_modules", name);
      const target = join(dir, "node_modules", name);
      mkdirSync(dirname(target), { recursive: true });
      symlinkSync(realpathSync(source), target, "junction");
    }
    noUndeclaredSeams(await check(dir, { allowExperimental: true }));
  });
}
