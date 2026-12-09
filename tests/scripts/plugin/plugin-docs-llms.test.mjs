import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import config from "../../../docs/plugins/.vitepress/config.mjs";

const sidebarFiles = () => config.themeConfig.sidebar.flatMap((group) => group.items.map((item) => (item.link === "/" ? "index.md" : `${item.link.slice(1)}.md`)));

const scratch = mkdtempSync(join(tmpdir(), "plugin-docs-llms-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

async function buildEnd(base) {
  const outDir = join(scratch, base.replaceAll("/", "_") || "root");
  rmSync(outDir, { recursive: true, force: true });
  mkdirSync(outDir, { recursive: true });
  await config.buildEnd({ outDir, site: { title: config.title, description: config.description, base, themeConfig: config.themeConfig } });
  return { outDir, read: (name) => readFileSync(join(outDir, name), "utf8") };
}

test("the site build writes llms.txt listing every page as markdown under the site's base, and each page beside it", async () => {
  const { outDir, read } = await buildEnd("/Fuyu/");
  const index = read("llms.txt");
  assert.match(index, /^# 浮屿插件\n\n> 给浮屿写插件/);
  const links = [...index.matchAll(/^- \[[^\]]+\]\((\/Fuyu\/[^)]+\.md)\)$/gm)].map((match) => match[1].slice("/Fuyu/".length));
  const sections = [...index.matchAll(/^## (.+)$/gm)].map((match) => match[1]);
  assert.deepEqual(sections, config.themeConfig.sidebar.map((group) => group.text));
  assert.deepEqual(links, sidebarFiles());
  for (const name of links) assert.ok(existsSync(join(outDir, name)), name);
  assert.deepEqual(readdirSync(outDir).sort(), [...links, "llms-full.txt", "llms.txt"].sort());
});

test("each page's markdown is the source as written, with links leaving the plugin docs sent to GitHub", async () => {
  const { read } = await buildEnd("/");
  const cli = read("cli.md");
  const source = readFileSync(new URL("../../../docs/plugins/cli.md", import.meta.url), "utf8").replaceAll("\r\n", "\n");
  assert.equal(cli.split("\n")[0], source.split("\n")[0]);
  assert.match(cli, /\]\(errors\.md\)/);
  assert.doesNotMatch(cli, /\]\(\.\.\//);
  const home = read("index.md");
  assert.match(home, /\(https:\/\/github\.com\/TixXin\/fuyu\/blob\/main\/\.github\/workflows\/plugin-docs\.yml\)/);
  assert.doesNotMatch(home, /\]\(README\.md/);
  assert.match(read("llms.txt"), /^- \[命令行\]\(\/cli\.md\)$/m);
});

test("llms-full.txt holds every page in sidebar order, each under a comment naming its file", async () => {
  const { read } = await buildEnd("/Fuyu/");
  const full = read("llms-full.txt");
  const order = [...full.matchAll(/^<!-- \/Fuyu\/(.+\.md) -->$/gm)].map((match) => match[1]);
  assert.deepEqual(order, sidebarFiles());
  for (const name of order) assert.ok(full.includes(read(name).trim()), name);
});
