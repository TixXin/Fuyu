import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { chineseOnly } from "./bilingual.mjs";
import { oneLanguage } from "./language.mjs";
import { headingsOf, languageLines, mapLinks, resolvePath, sectionsOf, shiftHeadings } from "./markdown.mjs";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const GITHUB = "https://github.com/TixXin/fuyu";
const NUMBERED = /^(#{1,6}\s+)(?:\d+\.\s+|[一二三四五六七八九十]+、)/;
const bareTitle = (section) => section.title.replace(/^(?:\d+\.\s+|[一二三四五六七八九十]+、)/, "");

export function createSources(root = ROOT, bilingual = []) {
  const cache = new Map();
  return (file) => {
    if (!cache.has(file)) {
      const raw = readFileSync(join(root, file), "utf8").replaceAll("\r\n", "\n");
      const text = bilingual.includes(file) ? chineseOnly(raw) : raw;
      const sections = sectionsOf(text);
      const original = bilingual.includes(file) ? headingsOf(raw).map((heading) => heading.slug) : sections.map((section) => section.slug);
      if (original.length !== sections.length) throw new Error(`${file}: headings were lost while keeping one language`);
      cache.set(file, { file, text, lines: text.split("\n"), langs: languageLines(text), sections: sections.map((section, index) => ({ ...section, anchor: original[index] })) });
    }
    return cache.get(file);
  };
}

function find(source, title) {
  const matches = source.sections.filter((section) => bareTitle(section) === title || section.title === title);
  const top = Math.min(...matches.map((section) => section.depth));
  const shallow = matches.filter((section) => section.depth === top);
  if (shallow.length !== 1) throw new Error(`${source.file}: ${matches.length ? "several headings" : "no heading"} called "${title}"`);
  return shallow[0];
}

const withoutBlocks = (text, starts) => (starts.length ? text.split("\n\n").filter((block) => !starts.some((start) => block.startsWith(start))).join("\n\n") : text);

function claimed(pages, read) {
  const parts = pages.flatMap((page) => page.parts.filter((part) => part.from && part.at));
  return new Set(parts.map((part) => `${part.from}@${find(read(part.from), part.at).line}`));
}

function cut(source, part, taken, lang) {
  const top = part.at ? find(source, part.at) : source.sections[0];
  const skip = new Set(part.without ?? []);
  const inside = source.sections.filter((section) => section.line > top.line && section.line < top.end);
  const dropped = part.intro
    ? [{ line: top.firstChild, end: top.end }]
    : inside.filter((section) => skip.has(bareTitle(section)) || ((part.at || part.rest) && taken.has(`${source.file}@${section.line}`)));
  const used = (line) => (source.langs[line] === "" || source.langs[line] === lang) && !dropped.some((range) => line >= range.line && line < range.end);
  const kept = [];
  for (let line = part.heading ? top.line : top.line + 1; line < top.end; line += 1) if (used(line)) kept.push(source.lines[line]);
  const text = withoutBlocks(kept.join("\n").replace(/^\s+|\s+$/g, ""), part.drop ?? []);
  const headings = inside.filter((section) => used(section.line));
  const depth = part.heading ? top.depth - 2 : top.depth - 1;
  return { text: shiftHeadings(text, -depth), headings: part.heading ? [top, ...headings] : headings, top: part.heading ? null : top };
}

export function assemble(pages, read, urlOf, aliases = {}) {
  const taken = claimed(pages, read);
  const index = new Map();
  const place = (file, anchor, value) => {
    const key = `${file}#${anchor}`;
    if (!index.has(key)) index.set(key, []);
    index.get(key).push(value);
  };
  const renamed = (page, text) => text.split("\n").map((line) => (/^#{2,6} /.test(line) && page.rename?.[line.replace(/^#+ /, "")] ? line.replace(/ .+$/, ` ${page.rename[line.replace(/^#+ /, "")]}`) : line)).join("\n");
  const drafts = pages.map((page) => {
    const chunks = page.parts.map((part) => {
      if (part.text !== undefined) return { file: page.source ?? "", text: part.text, marks: headingsOf(part.text).map(() => null) };
      const source = read(part.from);
      const piece = cut(source, part, taken, page.lang);
      if (piece.top) place(part.from, piece.top.anchor, { page, hash: "" });
      if (!part.at) place(part.from, "", { page, hash: "" });
      return { file: part.from, text: part.mixed === false ? piece.text : oneLanguage(piece.text, page.lang), marks: piece.headings.map((heading) => heading.anchor) };
    });
    const texts = chunks.map((chunk) => ({ ...chunk, text: renamed(page, chunk.text.split("\n").map((line) => line.replace(NUMBERED, "$1")).join("\n")) }));
    const slugs = headingsOf(texts.map((chunk) => chunk.text).join("\n\n")).map((heading) => heading.slug);
    let at = 0;
    for (const chunk of texts) {
      const count = headingsOf(chunk.text).length;
      if (count !== chunk.marks.length) throw new Error(`${page.slug}: ${chunk.file} has ${count} headings, expected ${chunk.marks.length}`);
      chunk.marks.forEach((anchor, offset) => anchor && place(chunk.file, anchor, { page, hash: slugs[at + offset] }));
      at += count;
    }
    return { page, texts };
  });
  const choose = (found, page) => found.find((item) => item.page === page) ?? found.find((item) => item.page.lang === page.lang) ?? found[0];
  const missing = [];
  const chapters = (file, number) => read(file).sections.find((section) => section.depth === 2 && section.title.startsWith(`${number}. `));
  const linkFrom = (file, page) => (url) => {
    const own = /^https:\/\/fuyu\.tix\.xin\/zh\/docs\/next\/(?:rust|node)\/([\w-]+)\/(#.*)?$/.exec(url);
    if (own) return page.lang ? `/docs/next/${page.lang}/${own[1]}/${own[2] ?? ""}` : url.replace("https://fuyu.tix.xin/zh", "");
    if (!file || /^(?:[a-z][a-z0-9+.-]*:|\/)/i.test(url)) return null;
    const { file: target, hash } = resolvePath(file, url);
    const line = /^L\d+/.test(hash);
    const found = index.get(`${target}#${hash}`);
    if (!found && hash && !line && index.has(`${target}#`) && !read(target).sections.some((section) => section.anchor === hash)) missing.push(`${page.slug}: ${url}`);
    if (found && !line) {
      const hit = choose(found, page);
      return hit.page === page && hit.hash ? `#${hit.hash}` : `${urlOf(hit.page)}${hit.hash ? `#${hit.hash}` : ""}`;
    }
    if (!hash && aliases[target]) return `/docs/${aliases[target]}/`;
    const clean = target.replace(/\/$/, "");
    return `${GITHUB}/${/\.[A-Za-z0-9]+$/.test(clean) ? "blob" : "tree"}/main/${encodeURI(clean)}${hash ? `#${hash}` : ""}`;
  };
  const chapterLinks = (chunk, page) => chunk.text.replace(/第 (\d+) 节/g, (whole, number) => {
    const chapter = chunk.file.endsWith("GUIDE.md") ? chapters(chunk.file, number) : null;
    const found = chapter && index.get(`${chunk.file}#${chapter.anchor}`);
    return found ? `[${chapter.title.replace(/^\d+\.\s+/, "")}](${urlOf(choose(found, page).page)})` : whole;
  });
  const built = drafts.map(({ page, texts }) => {
    const body = texts.map((chunk) => mapLinks(chunk.text, linkFrom(chunk.file, page))).map((text, i) => chapterLinks({ ...texts[i], text }, page)).filter(Boolean).join("\n\n");
    return { ...page, body: body.replaceAll("FUYU plugin", "fuyu plugin").replace(/\n{3,}/g, "\n\n").trim() };
  });
  return { pages: built, missing };
}
