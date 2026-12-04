import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { PLUGIN_DOCS, pluginDocFiles, rewriteDocLinks } from "../plugins-v3/sdk-docs.mjs";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const INDEX = "index.md";

const sourceOf = (link) => (link === "/" ? "README.md" : `${link.replace(/^\//, "")}.md`);
const outputOf = (link) => (link === "/" ? INDEX : `${link.replace(/^\//, "")}.md`);

export function pageMarkdown(name, root = ROOT) {
  const pages = new Set(pluginDocFiles(root));
  const text = readFileSync(join(root, PLUGIN_DOCS, name), "utf8").replaceAll("\r\n", "\n");
  return rewriteDocLinks(text, (file) => pages.has(file)).replace(/\]\(README\.md(?=[#)])/g, `](${INDEX}`);
}

export function llmsFiles({ title, description, base = "/", sidebar }, root = ROOT) {
  const groups = sidebar.map((group) => ({ text: group.text, pages: group.items.map((item) => ({ text: item.text, file: outputOf(item.link), markdown: pageMarkdown(sourceOf(item.link), root) })) }));
  const pages = groups.flatMap((group) => group.pages);
  const index = [
    `# ${title}`,
    "",
    `> ${description}`,
    "",
    "浮屿（Fuyu）是一个桌面悬浮岛效率工具，这是给它写插件的文档。每一页都有同名的 `.md`，全部内容合在 `llms-full.txt`。装了 npm 包 `fuyu-plugin` 的项目里，和装的版本一致的同一套文档在 `node_modules/fuyu-plugin/docs/`。",
    ...groups.flatMap((group) => ["", `## ${group.text}`, "", ...group.pages.map((page) => `- [${page.text}](${base}${page.file})`)]),
  ].join("\n");
  const full = [`# ${title}`, "", `> ${description}`, ...pages.map((page) => `\n<!-- ${base}${page.file} -->\n\n${page.markdown.trim()}`)].join("\n");
  return new Map([["llms.txt", `${index}\n`], ["llms-full.txt", `${full}\n`], ...pages.map((page) => [page.file, page.markdown])]);
}

export function writeLlmsFiles(outDir, site, root = ROOT) {
  const files = llmsFiles(site, root);
  for (const [name, text] of files) writeFileSync(join(outDir, name), text);
  return [...files.keys()];
}
