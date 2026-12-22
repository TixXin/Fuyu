import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { EMPTY_STATE, METHODS, TOPICS } from "../../../plugins/v3/official/selection-ask/src/model.ts";
import { loadWindowPart } from "./windowPart.mjs";

test("the copy button says copied only for the answer that was copied", async (t) => {
  const first = { ...EMPTY_STATE, status: "done", selection: "text", answer: "first answer", updatedAt: 1 };
  const view = await renderSlot(await loadWindowPart("selection-ask", "island.tsx"), { calls: { [METHODS.getState]: first } });
  t.after(() => view.unmount());
  const copied = [];
  Object.defineProperty(view.window.navigator, "clipboard", { configurable: true, value: { writeText: async (value) => void copied.push(value) } });
  await view.click(view.getByText("复制回答"));
  assert.ok(view.getByText("已复制"));
  await view.emit(TOPICS.state, { ...first, answer: "second answer", updatedAt: 2 });
  await view.click(view.getByText("复制回答"));
  assert.deepEqual(copied, ["first answer", "second answer"]);
});
