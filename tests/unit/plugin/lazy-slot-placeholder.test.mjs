import assert from "node:assert/strict";
import test from "node:test";
import { createSlots } from "../../../packages/plugin-base/src/client/slots.mjs";
import { SLOTS } from "../../../packages/plugin-base/src/protocol.mjs";
import { defineSlot, isLazySlotPlaceholder, markLazySlotPlaceholder } from "../../../src/desktop/ui/features/plugin-kernel/slots.ts";

test("lazy slot placeholder never overwrites an already-registered real item, even while owner is disabled", () => {
  const registry = createSlots({
    "island.runner/v1": SLOTS["island.runner/v1"],
    "settings.section/v1": SLOTS["settings.section/v1"],
  });
  const runnerSlot = defineSlot("island.runner/v1", registry);
  const sectionSlot = defineSlot("settings.section/v1", registry);

  const RealTodosRunner = () => null;
  const LazyTodosPlaceholder = markLazySlotPlaceholder(() => null);
  assert.equal(isLazySlotPlaceholder(RealTodosRunner), false);
  assert.equal(isLazySlotPlaceholder(LazyTodosPlaceholder), true);

  const removeReal = runnerSlot.add({ id: "todos.runner", component: RealTodosRunner }, "todos");
  const removeIgnoredPlaceholder = runnerSlot.add({ id: "todos.runner", component: LazyTodosPlaceholder }, "todos");

  assert.equal(runnerSlot.items().length, 1);
  assert.equal(runnerSlot.items()[0].component, RealTodosRunner);

  removeIgnoredPlaceholder();
  assert.equal(runnerSlot.items()[0].component, RealTodosRunner);

  registry.setDisabledOwners(["todos"]);
  assert.equal(runnerSlot.items().length, 0);
  runnerSlot.add({ id: "todos.runner", component: LazyTodosPlaceholder }, "todos");
  registry.setDisabledOwners([]);
  assert.equal(runnerSlot.items().length, 1);
  assert.equal(runnerSlot.items()[0].component, RealTodosRunner);

  const RealSection = () => null;
  const LazySection = markLazySlotPlaceholder(() => null);
  sectionSlot.add({ id: "appearance.desktopWidgets", category: "appearance", order: 20, component: RealSection }, "desktop-widgets");
  sectionSlot.add({ id: "appearance.desktopWidgets", category: "appearance", order: 20, component: LazySection }, "desktop-widgets");
  assert.equal(sectionSlot.items("appearance")[0].component, RealSection);

  removeReal();
  assert.equal(runnerSlot.items().length, 0);
  const removePlaceholder = runnerSlot.add({ id: "todos.runner", component: LazyTodosPlaceholder }, "todos");
  assert.equal(runnerSlot.items().length, 1);
  assert.equal(runnerSlot.items()[0].component, LazyTodosPlaceholder);
  removePlaceholder();
});

test("real item arriving after a lazy placeholder replaces it in place and preserves registration order", () => {
  const registry = createSlots({
    "island.widget/v1": SLOTS["island.widget/v1"],
  });
  const widgetSlot = defineSlot("island.widget/v1", registry);

  const LazyAlpha = markLazySlotPlaceholder(() => null);
  const LazyBeta = markLazySlotPlaceholder(() => null);
  const RealAlpha = () => null;
  const RealBeta = () => null;

  widgetSlot.add({ id: "alpha", order: 10, sizes: ["s"], component: LazyAlpha }, "alpha");
  widgetSlot.add({ id: "beta", order: 10, sizes: ["s"], component: LazyBeta }, "beta");

  widgetSlot.add({ id: "beta", order: 10, sizes: ["s"], component: RealBeta }, "beta");
  widgetSlot.add({ id: "alpha", order: 10, sizes: ["s"], component: RealAlpha }, "alpha");

  const items = widgetSlot.items();
  assert.deepEqual(items.map((item) => item.id), ["alpha", "beta"]);
  assert.equal(items[0].component, RealAlpha);
  assert.equal(items[1].component, RealBeta);
});

test("lazy placeholder does not overwrite an existing external plugin item with the same id", () => {
  const registry = createSlots({
    "island.widget/v1": SLOTS["island.widget/v1"],
  });
  const widgetSlot = defineSlot("island.widget/v1", registry);

  const ExternalWidget = () => null;
  const LazyPlaceholder = markLazySlotPlaceholder(() => null);

  registry.add("island.widget/v1", { id: "shared-card", order: 10, sizes: ["m"], component: ExternalWidget }, "@third-party/card", { external: true });
  widgetSlot.add({ id: "shared-card", order: 10, sizes: ["m"], component: LazyPlaceholder }, "todos");

  const items = widgetSlot.items();
  assert.equal(items.length, 1);
  assert.equal(items[0].component, ExternalWidget);
  assert.equal(items[0].owner, "@third-party/card");
});
