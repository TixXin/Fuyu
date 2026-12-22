import assert from "node:assert/strict";
import test from "node:test";
import { FIRST_ROW, rowAt, selectedRow } from "../../../src/desktop/ui/features/search/selection.ts";

test("the row picked with the arrow keys stays picked when a late source puts rows above it", () => {
  const picked = rowAt(["app", "todo", "file"], 1);
  assert.equal(selectedRow(picked, ["calc", "app", "late", "todo", "file"]), 3);
});

test("the first row stays the first row until another one is picked", () => {
  assert.equal(selectedRow(FIRST_ROW, ["calc", "app"]), 0);
  assert.equal(selectedRow(FIRST_ROW, []), -1);
});

test("a picked row that is gone leaves the pick at the same place inside the list", () => {
  const picked = rowAt(["app", "todo", "file"], 2);
  assert.equal(selectedRow(picked, ["app", "todo", "other", "more"]), 2);
  assert.equal(selectedRow(picked, ["app"]), 0);
});
