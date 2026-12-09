#!/usr/bin/env node
import { existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const previewDir = path.resolve(here, "..", "doc-preview");
const REPO_BLOB = "https://github.com/TixXin/fuyu/blob/main/";
const SITE_ORIGIN = "https://fuyu.tix.xin";

function fail(message) {
  console.error(`fuyu-doc-share: ${message}`);
  process.exit(1);
}

function parseArgs(argv) {
  const options = { siteDir: path.resolve(here, "..", "..", "..", "..", "fuyu-desktop") };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--slug") options.slug = argv[++i];
    else if (arg === "--title") options.title = argv[++i];
    else if (arg === "--site-dir") options.siteDir = path.resolve(argv[++i]);
    else if (arg === "--remove") options.remove = argv[++i];
    else if (arg === "-h" || arg === "--help") options.help = true;
    else if (!options.file) options.file = arg;
    else fail(`unexpected argument ${arg}`);
  }
  return options;
}

function sanitizeSlug(raw) {
  const clean = String(raw || "")
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  if (!clean || clean.includes("..")) fail(`invalid slug: ${raw}`);
  return clean;
}

function gitRoot(dir) {
  for (let current = dir; ; current = path.dirname(current)) {
    if (existsSync(path.join(current, ".git"))) return current;
    if (path.dirname(current) === current) return null;
  }
}

function frontMatter(text) {
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(text);
  if (!match) return { meta: [], body: text };
  const meta = match[1]
    .split(/\r?\n/)
    .map((line) => /^([\w-]+):\s*(.*)$/.exec(line))
    .filter(Boolean)
    .map((m) => [m[1], m[2]]);
  return { meta, body: text.slice(match[0].length) };
}

const scriptJson = (value) => JSON.stringify(value).replace(/</g, "\\u003c");
const escapeHtml = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

const SHARE_CSS_EXTRA = `
@media (hover: none) {
  .note-button { opacity: 0.78; }
}
@media (max-width: 640px) {
  .bar { padding: 0 12px; gap: 8px; }
  .bar__title { max-width: 52%; }
  .bar__source,
  .bar button[data-action="toc"],
  .bar button[data-action="copy"],
  .bar button[data-action="print"] { display: none; }
}
`;

function renderPage({ title, source, markdown, meta, baseUrl, rootUrl }) {
  const marked = readFileSync(path.join(previewDir, "vendor", "marked.umd.js"), "utf8");
  const css = `${readFileSync(path.join(previewDir, "page.css"), "utf8")}\n${SHARE_CSS_EXTRA}`;
  const pageJs = readFileSync(path.join(previewDir, "page.js"), "utf8").replace(
    'document.querySelector(".doc__footer").textContent = `${data.source} · 生成于 ${data.generated} · 文件改了以后重新运行 preview.mjs，再刷新这一页`;',
    'document.querySelector(".doc__footer").textContent = `Fuyu 分享文档 · ${data.source} · 更新于 ${data.generated}`;',
  );
  const data = {
    markdown,
    meta,
    baseUrl,
    rootUrl,
    source,
    generated: new Date().toLocaleString("zh-CN", { hour12: false, timeZone: "Asia/Shanghai" }),
  };
  return `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow">
<title>${escapeHtml(title)} · Fuyu</title>
<style>${css}</style>
<script>try{const t=localStorage.getItem("doc-preview-theme");if(t)document.documentElement.dataset.theme=t}catch{}</script>
</head>
<body>
<header class="bar">
  <span class="bar__title">${escapeHtml(title)}</span>
  <span class="bar__source" title="${escapeHtml(source)}">${escapeHtml(source)}</span>
  <span class="bar__actions">
    <button type="button" data-action="feedback" title="把各节的批注整理成 Markdown 复制，发回讨论">复制反馈</button>
    <button type="button" data-action="toc" aria-label="目录">目录</button>
    <button type="button" data-action="theme" aria-label="切换深浅色">深浅色</button>
    <button type="button" data-action="copy" aria-label="复制 Markdown 原文">复制原文</button>
    <button type="button" data-action="print" aria-label="打印">打印</button>
  </span>
</header>
<div class="layout">
  <nav class="toc" aria-label="目录"></nav>
  <main class="doc"><article class="markdown"></article><footer class="doc__footer"></footer></main>
</div>
<script id="doc-data" type="application/json">${scriptJson(data)}</script>
<script>${marked}</script>
<script>${pageJs}</script>
</body>
</html>
`;
}

const options = parseArgs(process.argv.slice(2));
if (options.help || (!options.file && !options.remove)) {
  console.log("Usage:");
  console.log("  node .claude/skills/fuyu-doc-share/render.mjs <file.md> [--slug <slug>] [--title <text>] [--site-dir <dir>]");
  console.log("  node .claude/skills/fuyu-doc-share/render.mjs --remove <slug> [--site-dir <dir>]");
  process.exit(options.help ? 0 : 1);
}

const shareRoot = path.join(options.siteDir, "classic", "public", "share");
if (!existsSync(path.join(options.siteDir, "classic", "public"))) {
  fail(`fuyu-desktop classic/public not found under ${options.siteDir}`);
}

if (options.remove) {
  const slug = sanitizeSlug(options.remove);
  const targetDir = path.join(shareRoot, slug);
  if (!existsSync(targetDir)) fail(`share page not found: ${targetDir}`);
  rmSync(targetDir, { recursive: true, force: true });
  console.log(`fuyu-doc-share: removed ${targetDir}`);
  console.log(`fuyu-doc-share: URL ${SITE_ORIGIN}/share/${slug}/ will return 404 after deploy`);
  process.exit(0);
}

const sourceAbs = path.resolve(options.file);
if (!existsSync(sourceAbs) || !statSync(sourceAbs).isFile()) fail(`no such file: ${sourceAbs}`);

const root = gitRoot(path.dirname(sourceAbs));
const relPath = root ? path.relative(root, sourceAbs).split(path.sep).join("/") : path.basename(sourceAbs);
const relDir = path.posix.dirname(relPath);
const baseUrl = relDir && relDir !== "." ? `${REPO_BLOB}${relDir}/` : REPO_BLOB;
const slug = sanitizeSlug(options.slug ?? path.basename(sourceAbs).replace(/\.[^.]+$/, ""));

const { meta, body } = frontMatter(readFileSync(sourceAbs, "utf8").replace(/^\uFEFF/, ""));
const heading = /^#\s+(.+)$/m.exec(body)?.[1].trim();
const metaTitle = meta.find(([key]) => key === "title")?.[1];
const title = options.title ?? heading ?? metaTitle ?? slug;

const outDir = path.join(shareRoot, slug);
const outFile = path.join(outDir, "index.html");
mkdirSync(outDir, { recursive: true });
writeFileSync(outFile, renderPage({ title, source: relPath, markdown: body, meta, baseUrl, rootUrl: REPO_BLOB }));

console.log(`fuyu-doc-share: wrote ${outFile}`);
console.log(`fuyu-doc-share: url ${SITE_ORIGIN}/share/${slug}/`);
