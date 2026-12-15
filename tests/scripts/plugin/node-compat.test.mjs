import assert from "node:assert/strict";
import { test } from "node:test";
import { verdict } from "../../../scripts/plugins-v3/node-compat.mjs";

test("a plugin asleep until it is needed passes the Node compatibility check, a failed or missing one does not", () => {
  const plugins = [
    { id: "todos", state: "running" },
    { id: "file-shelf", state: "dormant" },
    { id: "music", state: "failed", error: "SyntaxError: bad token\n  at file.mjs" },
  ];
  assert.deepEqual(verdict(["todos", "file-shelf"], plugins), []);
  assert.deepEqual(verdict(["music", "calendar"], plugins), ["music: failed (SyntaxError: bad token)", "calendar: not loaded"]);
});
