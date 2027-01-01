import assert from "node:assert/strict";
import { test } from "node:test";
import { createSources } from "../../../scripts/plugin-docs/pages/assemble.mjs";
import { chineseOnly } from "../../../scripts/plugin-docs/pages/bilingual.mjs";
import { buildDocs } from "../../../scripts/plugin-docs/pages/build.mjs";
import { oneLanguage } from "../../../scripts/plugin-docs/pages/language.mjs";
import { eachLine, headingsOf } from "../../../scripts/plugin-docs/pages/markdown.mjs";
import { checkServices } from "../../../scripts/plugin-docs/pages/next-reference.mjs";
import { CONTENTS, NODES } from "../../../scripts/plugin-docs/pages/next-words.mjs";
import { checkV3Services } from "../../../scripts/plugin-docs/pages/v3-reference.mjs";

const { pages, missing } = buildDocs();
const bySlug = new Map(pages.map((page) => [page.slug, page]));

function codeLanguages(body) {
  const found = new Set();
  let inside = false;
  eachLine(body, (line, _, code) => {
    const mark = line.match(/^\s*(?:`{3,}|~{3,})(\w*)/);
    if (code && mark) {
      if (!inside && mark[1]) found.add(mark[1]);
      inside = !inside;
    }
  });
  return found;
}

test("every link between the site's plugin docs lands on a page and a heading that exist", () => {
  assert.deepEqual(missing, []);
  const broken = pages.flatMap((page) => [...page.body.matchAll(/\]\((\/docs\/[^)#\s]*|)(?:#([^)\s]+))?\)/g)].flatMap(([whole, path, hash]) => {
    if (!path && !hash) return [];
    const target = path ? bySlug.get(path.replace(/^\/docs\/|\/$/g, "")) : page;
    const lands = target && (!hash || headingsOf(target.body).some((heading) => heading.slug === decodeURIComponent(hash)));
    return lands ? [] : [`${page.slug}: ${whole}`];
  }));
  assert.deepEqual(broken, []);
});

test("every service a plugin can call is in the reference of its app, and nothing that is gone stays", () => {
  assert.deepEqual(checkServices(), { missing: [], extra: [] });
  assert.deepEqual(checkV3Services(createSources()("docs/plugins/services-and-slots.md")), { missing: [], extra: [] });
});

test("the Rust and the Node pages of Fuyu Next show code in their own language only", () => {
  const mixed = pages.filter((page) => page.lang).flatMap((page) => {
    const languages = codeLanguages(page.body);
    const foreign = page.lang === "rust" ? ["ts", "js", "typescript", "javascript"] : ["rust"];
    return foreign.filter((name) => languages.has(name)).map((name) => `${page.slug}: ${name}`);
  });
  assert.deepEqual(mixed, []);
});

test("text written for both languages is cut down to one, and what two plugins must agree on stays", () => {
  const text = "关窗用 `window`。Rust 写 `close(id)`，Node 写 `await close({ id })`。默认的仍开着。\n\n- Node 插件用 `readTime`，值为 `bigint`。结果是 `shown`。\n- 没有参数写 `()`，Node 那边是 `null`。\n\n| 操作 | Rust 插件 | Node 插件 |\n|---|---|---|\n| 退订 | `unwatch` | `off()` |";
  assert.equal(oneLanguage(text, "rust").replace(/\n+/g, "\n"), "关窗用 `window`。写 `close(id)`。默认的仍开着。\n- 没有参数写 `()`，Node 那边是 `null`。\n| 操作 | 写法 |\n|---|---|\n| 退订 | `unwatch` |");
  assert.match(oneLanguage(text, "node"), /写 `await close\(\{ id \}\)`。默认的仍开着。/);
  assert.doesNotMatch(oneLanguage(text, "node"), /close\(id\)|unwatch/);
});

test("a guide written in Chinese and English keeps its Chinese half, code and tables included", () => {
  const text = "## 1. 声明入口 / Declare the entry\n\n运行 `new`。\n\nRun `new` in the project and keep the lockfile.\n\n| 项目 / Field | 约定 / Rule |\n|---|---|\n| `name` | 用 `@作者/名字`。 / Use `@author/name`. |\n\n```ts\nconst value = await service.read()\n```";
  assert.equal(chineseOnly(text).replace(/ *\| */g, "|"), "## 1. 声明入口\n\n运行 `new`。\n\n|项目|约定|\n|---|---|\n|`name`|用 `@作者/名字`。|\n\n```ts\nconst value = await service.read()\n```");
});

test("the component reference tells every kind of component, with words of its own, in both languages", () => {
  for (const lang of ["rust", "node"]) {
    const { body } = bySlug.get(`next/${lang}/ref-view`);
    const kinds = headingsOf(body).filter((heading) => heading.depth === 3);
    assert.equal(kinds.length, Object.keys(NODES).length + Object.keys(CONTENTS).length, lang);
    assert.doesNotMatch(body, /undefined|```(?:rust|ts)\n\n```|#\[serde/, lang);
  }
  assert.match(bySlug.get("next/rust/ref-view").body, /\.confirm\(label: &str\)/);
  assert.match(bySlug.get("next/node/ref-view").body, /confirm\?: string +\/\/ 填了就要点两次/);
});

test("a link to a page of Fuyu Next's docs stays in the language being read", () => {
  for (const lang of ["rust", "node"]) {
    const { body } = bySlug.get(`next/${lang}/ui-ways`);
    assert.ok(body.includes(`](/docs/next/${lang}/ref-view/)`) && !body.includes("fuyu.tix.xin"), lang);
  }
});
