import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { pathToFileURL } from "node:url";

const SCOPES = ["docs/architecture/", "docs/design/", "docs/features/", "docs/plugins/"];
const SKIPPED = ["docs/architecture/history/"];
const OPEN_STATUS = /状态[:：][^\n]*?(草案|计划中|进行中|待用户确认|待定)/;
const OPEN_FM_STATUS = /^(draft|planned|in_progress|wip|草案|计划中|进行中|待用户确认|待定)$/i;
const HEAD_LINES = 12;
const MAX_AGE_DAYS = 30;
const MAX_REVIEW_DAYS = 90;

export function parseFrontMatter(markdown) {
  const normalized = markdown.replace(/\r\n/g, "\n");
  if (!normalized.startsWith("---\n")) return null;
  const end = normalized.indexOf("\n---\n", 4);
  if (end === -1) return null;
  const fields = {};
  for (const line of normalized.slice(4, end).split("\n")) {
    const colon = line.indexOf(":");
    if (colon <= 0) continue;
    const key = line.slice(0, colon).trim();
    const value = line.slice(colon + 1).trim();
    if (key && value) fields[key] = value;
  }
  return fields;
}

export function openStatusLine(markdown) {
  const fm = parseFrontMatter(markdown);
  if (fm?.status && OPEN_FM_STATUS.test(fm.status)) {
    return `status: ${fm.status}`;
  }
  const head = markdown.replace(/\r\n/g, "\n").split("\n").slice(0, HEAD_LINES).join("\n");
  const match = head.match(OPEN_STATUS);
  return match ? match[0] : null;
}

export function lastReviewedSeconds(markdown) {
  const fm = parseFrontMatter(markdown);
  if (!fm?.last_reviewed || !/^\d{4}-\d{2}-\d{2}$/.test(fm.last_reviewed)) return null;
  const ms = Date.parse(`${fm.last_reviewed}T00:00:00Z`);
  return Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
}

export function staleDocs(entries, nowSeconds, maxAgeDays = MAX_AGE_DAYS) {
  const limit = maxAgeDays * 86400;
  return entries
    .filter((entry) => {
      const refTime = Math.max(entry.changed || 0, entry.reviewed || 0);
      return entry.status && nowSeconds - refTime > limit;
    })
    .map((entry) => {
      const refTime = Math.max(entry.changed || 0, entry.reviewed || 0);
      return { ...entry, ageDays: Math.floor((nowSeconds - refTime) / 86400) };
    });
}

export function staleReviewedDocs(entries, nowSeconds, maxReviewDays = MAX_REVIEW_DAYS) {
  const limit = maxReviewDays * 86400;
  return entries
    .filter((entry) => entry.reviewed && nowSeconds - entry.reviewed > limit)
    .map((entry) => ({
      ...entry,
      ageDays: Math.floor((nowSeconds - entry.reviewed) / 86400),
    }));
}

function lastChanged(file) {
  const out = execFileSync("git", ["log", "-1", "--format=%ct", "--", file], { encoding: "utf8" }).trim();
  return Number(out) || 0;
}

function main() {
  const files = execFileSync("git", ["ls-files", "*.md"], { encoding: "utf8" })
    .split(/\r?\n/)
    .filter((file) => SCOPES.some((scope) => file.startsWith(scope)) && !SKIPPED.some((skip) => file.startsWith(skip)));
  const now = Math.floor(Date.now() / 1000);
  const parsed = files.map((file) => {
    const content = fs.readFileSync(file, "utf8");
    return {
      file,
      status: openStatusLine(content),
      reviewed: lastReviewedSeconds(content),
    };
  });
  const openEntries = parsed
    .filter((entry) => entry.status)
    .map((entry) => ({ ...entry, changed: lastChanged(entry.file) }));
  const stale = staleDocs(openEntries, now);
  const overdueReviews = staleReviewedDocs(parsed, now);
  for (const doc of stale) {
    console.log(`[check:doc-age] ${doc.file}  ${doc.ageDays} 天没改，状态写着「${doc.status}」`);
  }
  for (const doc of overdueReviews) {
    console.log(`[check:doc-age] ${doc.file}  已 ${doc.ageDays} 天未复核（last_reviewed）`);
  }
  console.log(
    `[check:doc-age] ${files.length} 份文档，${stale.length} 份未结束且超过 ${MAX_AGE_DAYS} 天没改，${overdueReviews.length} 份超过 ${MAX_REVIEW_DAYS} 天未复核（只提醒，不挂）`,
  );
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) main();
