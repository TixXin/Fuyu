#!/usr/bin/env node
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { assemble, createSources } from "./assemble.mjs";
import { NEXT_ALIASES, NEXT_BILINGUAL, NEXT_GROUPS, nextPages } from "./next-pages.mjs";
import { V3_ALIASES, V3_GROUPS, v3Pages } from "./v3-pages.mjs";

export function buildDocs(root) {
  const read = createSources(root, NEXT_BILINGUAL);
  const { pages, missing } = assemble([...v3Pages(read), ...nextPages()], read, (page) => `/docs/${page.slug}/`, { ...V3_ALIASES, ...NEXT_ALIASES });
  return {
    groups: { v3: V3_GROUPS, next: NEXT_GROUPS },
    pages: pages.map(({ slug, edition, lang, group, title, summary, body }) => ({ slug, edition, lang, group, title, summary, body })),
    missing,
  };
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const { missing, ...docs } = buildDocs();
  if (missing.length) {
    process.stderr.write(`这些链接指向不存在的小标题：\n${missing.join("\n")}\n`);
    process.exit(1);
  }
  const out = process.argv[2];
  if (out) writeFileSync(out, `${JSON.stringify(docs)}\n`);
  process.stdout.write(`${docs.pages.length} 页，${docs.pages.reduce((sum, page) => sum + page.body.length, 0)} 字${out ? `，写到 ${out}` : ""}\n`);
}
