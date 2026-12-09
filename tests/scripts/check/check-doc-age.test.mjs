import assert from "node:assert/strict";
import test from "node:test";
import { openStatusLine, staleDocs } from "../../../scripts/check-doc-age.mjs";

test("openStatusLine finds an unfinished status in the first lines", () => {
  assert.equal(openStatusLine("# T\n\n> 日期：2026-12-01。状态：草案，等用户确认。\n"), "状态：草案");
  assert.equal(openStatusLine("# T\n> 状态：已实现\n"), null);
});

test("openStatusLine ignores a status line past the header", () => {
  const body = ["# T", ...Array(20).fill("x"), "状态：草案"].join("\n");
  assert.equal(openStatusLine(body), null);
});

test("staleDocs keeps only docs older than the limit", () => {
  const now = 100 * 86400;
  const entries = [
    { file: "a.md", status: "状态：草案", changed: now - 31 * 86400 },
    { file: "b.md", status: "状态：草案", changed: now - 5 * 86400 },
  ];
  const stale = staleDocs(entries, now);
  assert.deepEqual(stale.map((entry) => [entry.file, entry.ageDays]), [["a.md", 31]]);
});
