import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { pathToFileURL } from "node:url";

const SCOPES = ["docs/architecture/", "docs/design/", "docs/features/", "docs/plugins/"];
const SKIPPED = ["docs/architecture/history/"];
const OPEN_STATUS = /状态[:：][^\n]*?(草案|计划中|进行中|待用户确认|待定)/;
const HEAD_LINES = 12;
const MAX_AGE_DAYS = 30;

export function openStatusLine(markdown) {
  const head = markdown.split(/\r?\n/).slice(0, HEAD_LINES).join("\n");
  const match = head.match(OPEN_STATUS);
  return match ? match[0] : null;
}

export function staleDocs(entries, nowSeconds, maxAgeDays = MAX_AGE_DAYS) {
  const limit = maxAgeDays * 86400;
  return entries
    .filter((entry) => entry.status && nowSeconds - entry.changed > limit)
    .map((entry) => ({ ...entry, ageDays: Math.floor((nowSeconds - entry.changed) / 86400) }));
}

function lastChanged(file) {
  const out = execFileSync("git", ["log", "-1", "--format=%ct", "--", file], { encoding: "utf8" }).trim();
  return Number(out) || 0;
}

function main() {
  const files = execFileSync("git", ["ls-files", "*.md"], { encoding: "utf8" })
    .split(/\r?\n/)
    .filter((file) => SCOPES.some((scope) => file.startsWith(scope)) && !SKIPPED.some((skip) => file.startsWith(skip)));
  const entries = files
    .map((file) => ({ file, status: openStatusLine(fs.readFileSync(file, "utf8")) }))
    .filter((entry) => entry.status)
    .map((entry) => ({ ...entry, changed: lastChanged(entry.file) }));
  const stale = staleDocs(entries, Math.floor(Date.now() / 1000));
  for (const doc of stale) console.log(`[check:doc-age] ${doc.file}  ${doc.ageDays} 天没改，状态行写着「${doc.status}」`);
  console.log(`[check:doc-age] ${files.length} 份文档，${stale.length} 份状态行未结束且超过 ${MAX_AGE_DAYS} 天没改（只提醒，不挂）`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) main();
