import assert from "node:assert/strict";
import test from "node:test";
import { PluginUriRouter, parsePluginUri } from "../src/app/uri.mjs";

test("parsePluginUri splits fuyu://plugin/<id>/<path>?query and rejects anything else", () => {
  assert.deepEqual(parsePluginUri("fuyu://plugin/fuyu/weather/city/today?unit=c&x=1"), { plugin: "@fuyu/weather", path: "city/today", query: { unit: "c", x: "1" }, url: "fuyu://plugin/fuyu/weather/city/today?unit=c&x=1" });
  assert.deepEqual(parsePluginUri("fuyu://plugin/fuyu/weather"), { plugin: "@fuyu/weather", path: "", query: {}, url: "fuyu://plugin/fuyu/weather" });
  for (const bad of ["fuyu://settings/fuyu/weather", "https://plugin/fuyu/weather", "fuyu://plugin/", "fuyu://plugin/weather", "fuyu://plugin/fuyu/weather/Bad Path", "fuyu://plugin/fuyu/weather/.hidden", 42]) assert.equal(parsePluginUri(bad), null, String(bad));
});

test("the router hands an opened link only to the named plugin's listeners, and a disposed listener stops hearing it", async () => {
  const router = new PluginUriRouter();
  const heard = [];
  const stop = router.listen("@fuyu/weather", (event) => heard.push(["weather", event.path, event.query]));
  router.listen("@fuyu/notes", () => heard.push(["notes"]));
  assert.equal(router.listening("@fuyu/weather"), true);
  assert.deepEqual(await router.open("fuyu://plugin/fuyu/weather/today?unit=c"), { plugin: "@fuyu/weather", delivered: 1 });
  assert.deepEqual(heard, [["weather", "today", { unit: "c" }]]);
  stop();
  assert.equal(router.listening("@fuyu/weather"), false);
  assert.deepEqual(await router.open("fuyu://plugin/fuyu/weather/today"), { plugin: "@fuyu/weather", delivered: 0 });
  assert.deepEqual(await router.open("not a link"), { delivered: 0 });
  router.listen("@x/broken", () => {
    throw new Error("boom");
  });
  assert.deepEqual(await router.open("fuyu://plugin/x/broken"), { plugin: "@x/broken", delivered: 1 });
});
