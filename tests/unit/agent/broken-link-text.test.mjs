import assert from "node:assert/strict";
import test from "node:test";
import { fileErrorText, remoteErrorText } from "../../../src/desktop/ui/features/agent-status/brokenLink.ts";

test("a prompt file whose link leads nowhere is explained in the user's language", () => {
  const gone = "这个文件指向的位置已经不在了";
  assert.equal(fileErrorText("/Users/a b/.gemini/GEMINI.md is a link to /gone, which does not exist", gone), gone);
  assert.equal(fileErrorText("Failed to read /x: denied", gone), "Failed to read /x: denied");
  assert.equal(remoteErrorText("/h/.dsh/AGENTS.md is a link to /gone, which does not exist", gone), `/h/.dsh/AGENTS.md: ${gone}`);
  assert.equal(remoteErrorText(null, gone), null);
});
