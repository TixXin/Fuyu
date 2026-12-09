import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import config, { githubSlug } from "../../../docs/plugins/.vitepress/config.mjs";
import { SOURCE, VITEPRESS, siteArgs } from "../../../scripts/plugin-docs/site.mjs";
import { docHref, pluginDocFiles } from "../../../scripts/plugins-v3/sdk-docs.mjs";

test("the site runs a pinned VitePress on docs/plugins and knows only dev, build and preview", () => {
  assert.match(VITEPRESS, /^vitepress@\d+\.\d+\.\d+$/);
  assert.deepEqual(siteArgs("build"), ["dlx", VITEPRESS, "build", SOURCE]);
  assert.deepEqual(siteArgs("dev", ["--port", "5000"]), ["dlx", VITEPRESS, "dev", SOURCE, "--port", "5000"]);
  assert.throws(() => siteArgs("deploy"), /usage: node scripts\/plugin-docs\/site\.mjs <dev\|build\|preview>/);
});

test("the Pages workflow builds with the same script under /Fuyu/, the path GitHub serves the repository at, and uploads what VitePress writes", () => {
  const workflow = readFileSync(new URL("../../../.github/workflows/plugin-docs.yml", import.meta.url), "utf8").replace(/\r/g, "");
  assert.match(workflow, /run: node scripts\/plugin-docs\/site\.mjs build\n\s+env:\n\s+FUYU_PLUGIN_DOCS_BASE: \/Fuyu\//);
  assert.match(workflow, /path: docs\/plugins\/\.vitepress\/dist/);
  assert.match(workflow, /paths:\n(?:\s+- .+\n)*\s+- docs\/plugins\/\*\*/);
});

test("every page of docs/plugins is in the sidebar once, and the sidebar names no missing page", () => {
  const linked = config.themeConfig.sidebar.flatMap((group) => group.items.map((item) => item.link));
  const pages = pluginDocFiles().map((name) => (name === "README.md" ? "/" : `/${name.replace(/\.md$/, "")}`));
  assert.deepEqual([...linked].sort(), [...pages].sort());
  assert.equal(new Set(linked).size, linked.length);
});

test("links that leave docs/plugins go to GitHub; links between its pages stay", () => {
  const rewritten = [];
  const md = { core: { ruler: { push: (name, rule) => rewritten.push(rule) } } };
  config.markdown.config(md);
  const link = (href) => {
    const attrs = new Map([["href", href]]);
    return { type: "link_open", attrGet: (key) => attrs.get(key), attrSet: (key, value) => attrs.set(key, value), attrs };
  };
  const links = ["cli.md#shots", "../architecture/plugins/v3-market.md", "README.md#开始写", "https://example.com/"].map(link);
  rewritten[0]({ tokens: [{ children: links }] });
  assert.deepEqual(links.map((token) => token.attrs.get("href")), ["cli.md#shots", "https://github.com/TixXin/fuyu/blob/main/docs/architecture/plugins/v3-market.md", "index.md#开始写", "https://example.com/"]);
  assert.equal(docHref("../../plugins/v3/official"), "https://github.com/TixXin/fuyu/tree/main/plugins/v3/official");
});

test("headings get GitHub's anchors on the site too, so every #anchor link in the docs lands on a heading", () => {
  assert.equal(config.markdown.anchor.slugify, githubSlug);
  assert.equal(githubSlug("让预览能点（demo）"), "让预览能点demo");
  assert.equal(githubSlug("5. 图标"), "5-图标");
  assert.equal(githubSlug("让 AI 来写"), "让-ai-来写");
  const read = (name) => readFileSync(new URL(`../../../docs/plugins/${name}`, import.meta.url), "utf8").replace(/\r/g, "");
  const anchors = new Map(pluginDocFiles().map((name) => {
    const counts = new Map();
    const found = new Set();
    let fenced = false;
    for (const line of read(name).split("\n")) {
      if (line.startsWith("```")) fenced = !fenced;
      if (fenced || !/^#{1,6}\s/.test(line)) continue;
      const base = githubSlug(line.replace(/^#+\s+/, "").replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[`*]/g, "").trim());
      const seen = counts.get(base) ?? 0;
      counts.set(base, seen + 1);
      found.add(seen ? `${base}-${seen}` : base);
    }
    return [name, found];
  }));
  const broken = pluginDocFiles().flatMap((name) => [...read(name).matchAll(/\]\(([\w-]+\.md)?#([^)\s]+)\)/g)].map((match) => [match[1] ?? name, decodeURIComponent(match[2])]).filter(([target, anchor]) => !anchors.get(target)?.has(anchor)).map(([target, anchor]) => `${name} -> ${target}#${anchor}`));
  assert.deepEqual(broken, []);
});
