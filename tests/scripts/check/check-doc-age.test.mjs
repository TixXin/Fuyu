import assert from "node:assert/strict";
import test from "node:test";
import {
  lastReviewedSeconds,
  openStatusLine,
  parseFrontMatter,
  staleDocs,
  staleReviewedDocs,
} from "../../../scripts/check/check-doc-age.mjs";

test("openStatusLine finds an unfinished status in the first lines or front matter", () => {
  assert.equal(openStatusLine("# T\n\n> 日期：2026-12-01。状态：草案，等用户确认。\n"), "状态：草案");
  assert.equal(openStatusLine("# T\n> 状态：已实现\n"), null);
  assert.equal(openStatusLine("---\nstatus: draft\nlast_reviewed: 2026-12-08\n---\n\n# T\n"), "status: draft");
  assert.equal(openStatusLine("---\nstatus: active\nlast_reviewed: 2026-12-08\n---\n\n# T\n"), null);
});

test("openStatusLine ignores a status line past the header", () => {
  const body = ["# T", ...Array(20).fill("x"), "状态：草案"].join("\n");
  assert.equal(openStatusLine(body), null);
});

test("parseFrontMatter and lastReviewedSeconds read YAML headers across line endings", () => {
  const md = "---\r\nstatus: active\r\nlast_reviewed: 2026-12-08\r\n---\r\n# T\r\n";
  assert.deepEqual(parseFrontMatter(md), { status: "active", last_reviewed: "2026-12-08" });
  assert.equal(lastReviewedSeconds(md), Math.floor(Date.parse("2026-12-08T00:00:00Z") / 1000));
  assert.equal(lastReviewedSeconds("# No front matter\n"), null);
});

test("staleDocs keeps only docs older than the limit and respects newer last_reviewed", () => {
  const now = 100 * 86400;
  const entries = [
    { file: "a.md", status: "状态：草案", changed: now - 31 * 86400, reviewed: null },
    { file: "b.md", status: "状态：草案", changed: now - 5 * 86400, reviewed: null },
    { file: "c.md", status: "status: draft", changed: now - 40 * 86400, reviewed: now - 10 * 86400 },
  ];
  const stale = staleDocs(entries, now);
  assert.deepEqual(stale.map((entry) => [entry.file, entry.ageDays]), [["a.md", 31]]);
});

test("staleReviewedDocs flags docs whose last_reviewed exceeds 90 days", () => {
  const now = 200 * 86400;
  const entries = [
    { file: "old.md", reviewed: now - 95 * 86400 },
    { file: "fresh.md", reviewed: now - 10 * 86400 },
    { file: "none.md", reviewed: null },
  ];
  const overdue = staleReviewedDocs(entries, now);
  assert.deepEqual(overdue.map((entry) => [entry.file, entry.ageDays]), [["old.md", 95]]);
});
