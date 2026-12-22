import assert from "node:assert/strict";
import test from "node:test";
import { editTodoNote, editTodoTitle, mergeTodoNote } from "../../../src/desktop/ui/features/todos/editMerge.ts";

const image = (name, label = "截图") => `![${label}](</kept/${name}.png>)`;
const todo = (fields = {}) => ({ id: "t-1", title: "买牛奶", completed: false, createdAt: 1, ...fields });

test("only one side changed the note: that side is kept", () => {
  assert.equal(mergeTodoNote("两盒", "两盒，低脂", "两盒"), "两盒，低脂");
  assert.equal(mergeTodoNote("两盒", "两盒", "三盒"), "三盒");
  assert.equal(mergeTodoNote("两盒", "", "两盒"), "");
  assert.equal(mergeTodoNote("两盒", "三盒", "三盒"), "三盒");
});

test("both sides changed the note: what is being typed comes first and the other text follows", () => {
  assert.equal(mergeTodoNote("两盒", "两盒，低脂", "三盒"), "两盒，低脂 · 三盒");
  assert.equal(mergeTodoNote("", "低脂", "去楼下买"), "低脂 · 去楼下买");
  assert.equal(mergeTodoNote("两盒", "", "三盒"), "三盒");
  assert.equal(mergeTodoNote("两盒", "两盒，低脂", ""), "两盒，低脂");
  assert.equal(mergeTodoNote("", "低脂 · 去楼下买", "去楼下买"), "低脂 · 去楼下买");
  assert.equal(mergeTodoNote("两盒", "两盒，低脂", "两盒，低脂 · 三盒"), "两盒，低脂 · 三盒");
});

test("text from elsewhere that only happens to be part of what was typed is still kept", () => {
  assert.equal(mergeTodoNote("两盒", "12 盒", "2"), "12 盒 · 2");
  assert.equal(mergeTodoNote("两盒低脂", "两盒低脂，周五", "两盒"), "两盒低脂，周五 · 两盒");
  const renamed = editTodoTitle(todo({ title: "牛奶", note: "买牛奶两盒" }), "买酸奶", "买牛奶");
  assert.equal(renamed.note, "买牛奶两盒 · 牛奶");
});

test("text and images are compared apart, so an image added elsewhere survives a text edit", () => {
  assert.equal(mergeTodoNote("两盒", "低脂", `两盒 ${image("a")}`), `低脂 ${image("a")}`);
  assert.equal(mergeTodoNote(`两盒 ${image("a")}`, `低脂 ${image("a")}`, "两盒"), "低脂");
  assert.equal(mergeTodoNote(image("a"), `${image("a")} ${image("b")}`, `三盒 ${image("a")} ${image("c")}`), `三盒 ${image("a")} ${image("c")} ${image("b")}`);
  assert.equal(mergeTodoNote(`${image("a")} ${image("b")}`, image("a"), `三盒 ${image("a")} ${image("b")}`), `三盒 ${image("a")}`);
  assert.equal(mergeTodoNote("two", "two, low fat", `two ${image("a", "Screenshot")}`), `two, low fat ${image("a", "Screenshot")}`);
});

test("a note edit is merged into the todo as it is now", () => {
  const edited = editTodoNote(todo({ note: "三盒", focusMinutes: 25 }), "两盒，低脂", "两盒");
  assert.equal(edited.note, "两盒，低脂 · 三盒");
  assert.equal(edited.focusMinutes, 25);
  assert.equal(editTodoNote(todo({ note: "三盒" }), "两盒", undefined).note, "两盒");
});

test("a title typed here wins, and a title changed elsewhere meanwhile is kept in the note", () => {
  assert.equal(editTodoTitle(todo(), "买酸奶", "买牛奶").title, "买酸奶");
  const elsewhere = todo({ title: "买燕麦奶", note: `两盒 ${image("a")}` });
  assert.equal(editTodoTitle(elsewhere, "买牛奶", "买牛奶"), elsewhere);
  assert.equal(editTodoTitle(elsewhere, "买燕麦奶", "买牛奶"), elsewhere);
  const both = editTodoTitle(elsewhere, "买酸奶", "买牛奶");
  assert.deepEqual([both.title, both.note], ["买酸奶", `两盒 · 买燕麦奶 ${image("a")}`]);
  assert.equal(editTodoTitle(both, "买酸奶", "买牛奶"), both);
});
