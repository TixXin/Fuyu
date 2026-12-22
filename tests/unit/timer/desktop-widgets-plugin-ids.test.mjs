import assert from "node:assert/strict";
import test from "node:test";
import {
  firstWidgetIdOf,
  pluginIdOf,
  settlePluginWidgetIds,
  standsForWholePlugin,
} from "../../../src/desktop/ui/features/desktop-widgets/pluginWidgetIds.ts";

const CLOCK = "@fuyu/world-clock";
const registered = [
  { id: "note", owner: "@ann/notes" },
  { id: "world-clock-desktop", owner: CLOCK },
  { id: "world-clock-strip", owner: CLOCK },
];
const card = (extra) => ({ size: "m", x: 32, y: 48, ...extra });

test("putting a plugin on the desktop picks the first widget it registered, or waits when that is not known yet", () => {
  assert.equal(firstWidgetIdOf(CLOCK, registered), "world-clock-desktop");
  assert.equal(firstWidgetIdOf(CLOCK, []), CLOCK);
  assert.equal(firstWidgetIdOf("@fuyu/weather", []), "weather");
});

test("a card stored under the package name finds its widget again and keeps its place", () => {
  const old = card({ id: CLOCK, pluginId: CLOCK, width: 400, config: { zone: "UTC" } });
  const copy = card({ id: `${CLOCK}#2`, widgetId: CLOCK, pluginId: CLOCK, x: 400 });
  const others = [card({ id: "todos" }), card({ id: "world-clock-strip", pluginId: CLOCK })];
  assert.deepEqual(settlePluginWidgetIds([old, copy, ...others], registered), [
    { ...old, widgetId: "world-clock-desktop" },
    { ...copy, widgetId: "world-clock-desktop" },
    ...others,
  ]);
});

test("a card stored by 0.3.17, which kept no plugin id, is recognised too, and built-in cards are not taken", () => {
  const old = card({ id: CLOCK });
  assert.deepEqual(settlePluginWidgetIds([old], registered), [{ ...old, widgetId: "world-clock-desktop", pluginId: CLOCK }]);
  const todos = [card({ id: "todos" })];
  assert.equal(settlePluginWidgetIds(todos, [{ id: "list", owner: "todos" }]), todos);
});

test("a card is left alone while its plugin registered nothing, or when the package name is the widget's real id", () => {
  const waiting = [card({ id: CLOCK, pluginId: CLOCK })];
  assert.equal(settlePluginWidgetIds(waiting, [registered[0]]), waiting);
  const plain = [card({ id: "clock", pluginId: "clock" })];
  assert.equal(settlePluginWidgetIds(plain, [{ id: "clock-big", owner: "clock" }, { id: "clock", owner: "clock" }]), plain);
});

test("a card counts for its plugin whatever its widget is called", () => {
  assert.equal(pluginIdOf(card({ id: "world-clock-strip", pluginId: CLOCK })), CLOCK);
  assert.equal(pluginIdOf(card({ id: CLOCK, pluginId: CLOCK })), CLOCK);
  assert.equal(pluginIdOf(card({ id: "weather" })), "@fuyu/weather");
});

test("only the single row of a plugin that is not running stands for the whole plugin", () => {
  const sleeping = { id: CLOCK, owner: CLOCK };
  assert.equal(standsForWholePlugin(sleeping, [sleeping, registered[0]]), true);
  assert.equal(standsForWholePlugin(registered[1], registered), false);
  const clock = { id: "clock", owner: "clock" };
  assert.equal(standsForWholePlugin(clock, [clock, { id: "clock-big", owner: "clock" }]), false);
});
