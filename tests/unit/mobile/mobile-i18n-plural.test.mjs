import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";

const COUNTED = "files|tools|lines|edits|items|attachments|messages|sessions|characters|minutes|seconds|computers|approvals";

test("english copy of the session screens and cards never puts a count of one in front of a plural noun", () => {
  const bad = new RegExp(`\\b1 (?:more )?(?:${COUNTED})\\b`, "i");
  const session = /^(session|work|changes|md|edits|approval|tool|question|row)/;
  for (const [key, value] of Object.entries(en)) {
    if (!session.test(key)) continue;
    const withOne = value.replace(/\{\w+\}/g, "1");
    assert.doesNotMatch(withOne, bad, `${key}: ${value}`);
  }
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
