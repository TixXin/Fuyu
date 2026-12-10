import assert from "node:assert/strict";
import test from "node:test";
import { createLoader } from "@fuyu/plugin-base/client";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots.ts";

const Icon = () => null;
const SLOT = "side-dock.action/v1";

test("a plugin's island code adds side dock buttons, and they leave when the plugin stops", async () => {
  const registry = windowSlots("island");
  const run = () => {};
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async () => ({
      default: (ctx) => {
        ctx.slots.add(SLOT, { id: "note", label: { "zh-CN": "记一笔", en: "Note" }, component: Icon, run });
        ctx.slots.add(SLOT, { id: "share", component: Icon, run });
      },
    }),
  });
  await loader.sync([{ id: "notes#1", plugin: "@me/notes", window: "island", path: "notes/island.js", version: "1" }]);
  assert.deepEqual(registry.items(SLOT).map(({ id, owner, external }) => [id, owner, external]), [["note", "@me/notes", true], ["share", "@me/notes", true]]);
  await loader.sync([]);
  assert.deepEqual(registry.items(SLOT), []);
  await loader.stop();
});

test("one plugin gets at most two side dock buttons", () => {
  const registry = windowSlots("island");
  const remove = [registry.add(SLOT, { id: "a", component: Icon, run() {} }, "@me/many"), registry.add(SLOT, { id: "b", component: Icon, run() {} }, "@me/many")];
  assert.throws(() => registry.add(SLOT, { id: "c", component: Icon, run() {} }, "@me/many"), (error) => error.code === "too-many");
  for (const off of remove) off();
});
