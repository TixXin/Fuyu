import assert from "node:assert/strict";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { DEFAULT_MATRIX_DIR, findBrowser, planMatrix, run, shotsMatrix } from "../../../packages/plugin-cli/src/index.mjs";

const HELLO = fileURLToPath(new URL("../../../packages/plugin-cli/test/fixtures/hello", import.meta.url));

const ISLAND = `export default function apply(ctx: any) {
  function Page() {
    return <div data-page>{navigator.language === "en" ? "English" : "中文"}</div>;
  }
  ctx.slots.add("island.page/v1", { id: "probe", title: "Probe", component: Page });
}
`;

const SETTINGS = `import { useEffect, useState } from "react";

export default function apply(ctx: any) {
  function Section() {
    const [cups, setCups] = useState<number | null>(null);
    useEffect(() => {
      ctx.host.call("cups").then(setCups);
      ctx.host.call("unknown").catch(() => {});
    }, []);
    return <section data-section>{cups} cups</section>;
  }
  ctx.slots.add("settings.section/v1", { id: "probe", category: "pluginsV3", component: Section });
}
`;

const SAMPLE = `export default { now: "2031-05-06T07:08:09", host: { calls: { cups: 3 } } };\n`;

const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-matrix-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let next = 0;

function plugin({ island = true, settings = true } = {}) {
  const dir = join(scratch, `${++next}`, "probe");
  cpSync(HELLO, dir, { recursive: true });
  const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  pkg.fuyu.client = {};
  if (island) {
    writeFileSync(join(dir, "src", "island.tsx"), ISLAND);
    pkg.fuyu.client.island = "dist/island.js";
  }
  if (settings) {
    writeFileSync(join(dir, "src", "settings.tsx"), SETTINGS);
    pkg.fuyu.client.settings = "dist/settings.js";
  }
  writeFileSync(join(dir, "package.json"), JSON.stringify(pkg));
  mkdirSync(join(dir, "shots"));
  writeFileSync(join(dir, "shots", "sample.ts"), SAMPLE);
  return dir;
}

function capture(cwd) {
  const stdout = [];
  const stderr = [];
  return {
    io: { cwd, env: process.env, stdout: { write: (text) => stdout.push(text) }, stderr: { write: (text) => stderr.push(text) } },
    stdout: () => stdout.join(""),
    stderr: () => stderr.join(""),
  };
}

function pngSize(file) {
  const bytes = readFileSync(file);
  assert.equal(bytes.subarray(1, 4).toString("latin1"), "PNG", file);
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

function browser() {
  try {
    return findBrowser();
  } catch {
    return null;
  }
}

test("the matrix is every theme, language and width: eight cells with their own file names", () => {
  const plan = planMatrix();
  assert.equal(plan.length, 8);
  assert.equal(new Set(plan.map((cell) => cell.file)).size, 8);
  assert.deepEqual(plan[0], { theme: "dark", locale: "zh-CN", size: "wide", file: "dark-zh-CN-wide.png" });
  for (const cell of plan) assert.equal(cell.file, `${cell.theme}-${cell.locale}-${cell.size}.png`);
  assert.deepEqual(planMatrix({ theme: "light", size: "narrow" }).map((cell) => cell.file), ["light-zh-CN-narrow.png", "light-en-narrow.png"]);
  assert.throws(() => planMatrix({ size: "tiny" }), /--size is wide or narrow/);
  assert.equal(DEFAULT_MATRIX_DIR, "build/shots-matrix");
});

test("shots --matrix captures the island page and the settings section in all eight cells into build/shots-matrix, and leaves screenshots/ alone", async (t) => {
  if (!browser()) return t.skip("no Chrome, Edge or Chromium on this machine");
  const dir = plugin();
  const cli = capture(dir);
  assert.equal(await run(["shots", "--matrix"], cli.io), 0, cli.stderr());
  const outDir = join(dir, ...DEFAULT_MATRIX_DIR.split("/"));
  assert.deepEqual(readdirSync(outDir).sort(), planMatrix().map((cell) => cell.file).sort());
  assert.equal(existsSync(join(dir, "screenshots")), false);
  assert.equal(cli.stdout().match(/^wrote build[\\/]shots-matrix[\\/]\S+\.png \(\d+x\d+, (dark|light), (zh-CN|en), (wide|narrow)\)$/gm)?.length, 8, cli.stdout());
  assert.match(cli.stderr(), /no answer for "unknown"/);
  for (const theme of ["dark", "light"]) {
    for (const locale of ["zh-CN", "en"]) {
      const wide = pngSize(join(outDir, `${theme}-${locale}-wide.png`));
      const narrow = pngSize(join(outDir, `${theme}-${locale}-narrow.png`));
      assert.ok(narrow.width < wide.width, `${theme} ${locale}: ${narrow.width} vs ${wide.width}`);
    }
  }
  assert.notDeepEqual(readFileSync(join(outDir, "dark-en-wide.png")), readFileSync(join(outDir, "light-en-wide.png")));
});

test("a plugin with only a settings part gets a matrix too, narrowed by --theme and --locale", async (t) => {
  if (!browser()) return t.skip("no Chrome, Edge or Chromium on this machine");
  const dir = plugin({ island: false });
  const result = await shotsMatrix(dir, { theme: "light", locale: "en", outDir: join(dir, "out") });
  assert.deepEqual(result.files.map((cell) => [cell.file.slice(dir.length + 1).replaceAll("\\", "/"), cell.slots]), [
    ["out/light-en-wide.png", ["settings.section/v1"]],
    ["out/light-en-narrow.png", ["settings.section/v1"]],
  ]);
});

test("the matrix makes no cover, and needs an island, a settings or a plugin window part", async () => {
  const dir = plugin();
  const cli = capture(dir);
  assert.equal(await run(["shots", "--matrix", "--no-cover"], cli.io), 1);
  assert.match(cli.stderr(), /--matrix makes no cover/);
  await assert.rejects(shotsMatrix(plugin({ island: false, settings: false })), /has none of them/);
});
