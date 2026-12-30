import assert from "node:assert/strict";
import { test } from "node:test";
import { MAX_PAPER_LENGTH, mergePrefs, normalizePrefs } from "../../../plugins/v3/official/calculator/src/model.ts";
import { evaluatePaper } from "../../../plugins/v3/official/calculator/src/paper.ts";

test("scratch paper works out every line, ans is the result above", () => {
  const values = (paper) => evaluatePaper(paper).map((line) => line.value);
  assert.deepEqual(values("10+12-2*3/1"), [16]);
  assert.deepEqual(values("10+12=\n\nans/2\n3+\nans*3＝\n1/0"), [22, null, 11, null, 33, null]);
  assert.deepEqual(values("ans+1\n=\nhello"), [null, null, null]);
  assert.deepEqual(evaluatePaper(""), [{ expr: "", value: null }]);
});

test("scratch paper is kept with the other prefs, and older files start with an empty one", () => {
  assert.equal(normalizePrefs({ tab: "calc" }).paper, "");
  assert.equal(normalizePrefs({ paper: 3 }).paper, "");
  const kept = mergePrefs(normalizePrefs({}), { paper: "1+1\n2+2" });
  assert.equal(mergePrefs(kept, { tab: "paper" }).paper, "1+1\n2+2");
  assert.equal(mergePrefs(kept, { paper: "" }).paper, "");
  assert.equal(normalizePrefs({ paper: "1".repeat(MAX_PAPER_LENGTH + 5) }).paper.length, MAX_PAPER_LENGTH);
});
