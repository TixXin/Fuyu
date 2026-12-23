import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";

const NOUNS = "files|tools|lines|edits|items|attachments|messages|sessions|characters|minutes|seconds|computers|approvals|times|days|hours|devices|requests|results|rows|entries|apps|keys|credits|chars|bytes|words|photos|images|folders|steps|runs";
const FIXED_LIMITS = new Set(["attachErrTooMany", "quickReplyErrTooLong"]);
const DECIMAL_AMOUNTS = new Set(["usageCreditsLine", "usageCreditsTotal"]);

test("no english string puts a count of one in front of a plural noun", () => {
  const bad = new RegExp(`\\b1 (?:more |new |unread )?(?:${NOUNS})\\b`, "i");
  for (const [key, value] of Object.entries(en)) {
    if (FIXED_LIMITS.has(key) || DECIMAL_AMOUNTS.has(key)) continue;
    const withOne = value.replace(/\{\w+\}/g, "1");
    assert.doesNotMatch(withOne, bad, `${key}: ${value}`);
  }
});

test("the exempt strings are limits and decimal amounts, never counts of things", () => {
  assert.match(en.attachErrTooMany, /up to \{max\} items/);
  assert.match(en.quickReplyErrTooLong, /under \{max\} characters/);
  assert.match(en.usageCreditsLine, /^Used \{today\} credits/);
  assert.match(en.usageCreditsTotal, /\{total\} credits/);
});

test("the cards in the session use wording that reads right for one and for many", () => {
  const fill = (text, values) => text.replace(/\{(\w+)\}/g, (_, name) => String(values[name]));
  for (const count of [1, 2]) {
    assert.equal(fill(en.changesTitle, { n: count }), `Files changed: ${count}`);
    assert.equal(fill(en.workDone, { tools: count }), `Tools used: ${count}`);
    assert.equal(fill(en.workDoneFiles, { tools: count, files: count }), `Tools used: ${count} · Files changed: ${count}`);
    assert.equal(fill(en.workUsed, { tools: count }), `Tools so far: ${count}`);
    assert.equal(fill(en.editsHiddenLines, { count }), `Lines not shown: ${count}`);
  }
});
