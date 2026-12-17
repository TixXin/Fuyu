import assert from "node:assert/strict";
import test from "node:test";
import { changeAnnouncement } from "../../../src/mobile/src/ui/session/liveAnnounce.ts";

test("a status is spoken when it first appears and when it switches, never while it stays the same", () => {
  assert.equal(changeAnnouncement(null, "Writing a reply"), "Writing a reply");
  assert.equal(changeAnnouncement("Writing a reply", "Writing a reply"), null);
  assert.equal(changeAnnouncement("Writing a reply", "Running a command"), "Running a command");
});

test("an empty status is never spoken", () => {
  assert.equal(changeAnnouncement("Writing", ""), null);
  assert.equal(changeAnnouncement(null, null), null);
  assert.equal(changeAnnouncement(null, "   "), null);
});
