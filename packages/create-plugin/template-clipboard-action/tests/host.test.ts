import { assert, createTestHost, test } from "@fuyu/plugin-base/testing";
import { joinLines, joinLinesAction } from "../src/joinLines.ts";

test("the plugin starts even when the clipboard feature is switched off", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  await host.idle();
  host.expectStatus("running");
});

test("lines are joined with a space, hyphenated words and Chinese text without one", () => {
  assert.equal(joinLines("The quick brown\nfox jumps over\r\n  the lazy dog."), "The quick brown fox jumps over the lazy dog.");
  assert.equal(joinLines("an exam-\nple"), "an example");
  assert.equal(joinLines("浮屿是一个\n悬浮岛工具"), "浮屿是一个悬浮岛工具");
  assert.equal(joinLines("first\n\n\nsecond"), "first second");
});

test("the action is offered only for text with a line break, copies in the clipboard panel and answers in the selection bar", async () => {
  const copied: string[] = [];
  const action = joinLinesAction(async (text) => copied.push(text));
  assert.equal(action.match!({ id: "1", kind: "text", text: "one line" }), false);
  assert.equal(action.match!({ id: "2", kind: "image" }), false);
  const item = { id: "3", kind: "text" as const, text: "two\nlines" };
  assert.equal(action.match!(item), true);

  assert.deepEqual(await action.run({ item, locale: "en", surface: "clipboard" }), { text: "two lines" });
  assert.deepEqual(copied, ["two lines"]);
  assert.deepEqual(await action.run({ item, locale: "zh", surface: "selection" }), { text: "two lines" });
  assert.deepEqual(copied, ["two lines"], "the selection bar shows the result and leaves the clipboard alone");
});
