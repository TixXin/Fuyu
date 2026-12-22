import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_SETTINGS, withEverythingReset } from "../../../src/desktop/ui/lib/settings/settings.ts";

test("resetting every setting keeps the todo projects the user made", () => {
  const todoProjects = [{ id: "p1", name: "Work", color: "#2F2F37" }];
  const reset = withEverythingReset({ ...DEFAULT_SETTINGS, opacity: 60, appearanceMode: "glass", todoProjects });
  assert.deepEqual(reset.todoProjects, todoProjects);
  assert.deepEqual({ ...reset, todoProjects: [] }, DEFAULT_SETTINGS);
});
