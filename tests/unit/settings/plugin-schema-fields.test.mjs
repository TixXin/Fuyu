import { test } from "node:test";
import assert from "node:assert/strict";
import { blankValue, canAddItem, canRemoveItem, enumLabel, fieldKind, isFieldVisible, parseNumberDraft, toggleChoice } from "../../../src/desktop/ui/windows/settings/plugin-schema/schemaFields.ts";

test("each schema shape gets the control the author docs promise", () => {
  const kinds = [
    [{ type: "boolean" }, "boolean"],
    [{ type: "string", enum: ["a", "b"] }, "select"],
    [{ type: "array", items: { type: "string", enum: ["a", "b"] } }, "choices"],
    [{ type: "array", items: { type: "string" } }, "list"],
    [{ type: "object", properties: {} }, "object"],
    [{ type: "integer" }, "number"],
    [{ type: "string", format: "secret" }, "secret"],
    [{ type: "string", format: "file" }, "file"],
    [{ type: "string", format: "folder" }, "folder"],
    [{ type: "string", format: "multiline" }, "multiline"],
    [{ type: "string" }, "text"],
  ];
  for (const [field, kind] of kinds) assert.equal(fieldKind(field), kind, JSON.stringify(field));
});

test("a field with when shows only while the named fields hold one of the given values", () => {
  const field = { type: "string", when: { mode: ["custom", "advanced"], enabled: true } };
  assert.equal(isFieldVisible(field, { mode: "custom", enabled: true }), true);
  assert.equal(isFieldVisible(field, { mode: "advanced", enabled: true }), true);
  assert.equal(isFieldVisible(field, { mode: "simple", enabled: true }), false);
  assert.equal(isFieldVisible(field, { mode: "custom", enabled: false }), false);
  assert.equal(isFieldVisible({ type: "string" }, {}), true);
});

test("multi-select keeps the schema's order whatever order the boxes are ticked in", () => {
  const options = ["mon", "tue", "wed"];
  assert.deepEqual(toggleChoice(["wed"], "mon", true, options), ["mon", "wed"]);
  assert.deepEqual(toggleChoice(["mon", "wed"], "mon", false, options), ["wed"]);
  assert.deepEqual(toggleChoice(undefined, "tue", true, options), ["tue"]);
});

test("a new list item starts from the item default, the minimum or a blank object", () => {
  assert.equal(blankValue({ type: "integer", minimum: 5 }), 5);
  assert.equal(blankValue({ type: "string", enum: ["x", "y"] }), "x");
  assert.deepEqual(blankValue({ type: "object", properties: { url: { type: "string" }, on: { type: "boolean", default: true } } }), { url: "", on: true });
  const shared = { type: "array", default: ["a"] };
  const made = blankValue(shared);
  made.push("b");
  assert.deepEqual(shared.default, ["a"]);
});

test("add and remove respect maxItems and minItems, numbers parse only when finite, enum titles follow the locale", () => {
  assert.equal(canAddItem({ maxItems: 2 }, 2), false);
  assert.equal(canAddItem({}, 99), true);
  assert.equal(canRemoveItem({ minItems: 1 }, 1), false);
  assert.equal(parseNumberDraft(" 12 "), 12);
  assert.equal(parseNumberDraft("abc"), null);
  assert.equal(parseNumberDraft(""), null);
  const field = { enumTitles: { c: { "zh-CN": "摄氏", en: "Celsius" } } };
  assert.equal(enumLabel(field, "c", "zh-CN"), "摄氏");
  assert.equal(enumLabel(field, "c", "ja"), "Celsius");
  assert.equal(enumLabel(field, "f", "en"), "f");
});
