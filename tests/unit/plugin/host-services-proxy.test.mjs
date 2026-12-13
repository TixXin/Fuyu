import assert from "node:assert/strict";
import { test } from "node:test";
import { createWindowServices } from "@fuyu/plugin-base/client/window-services";
import { translatorV1 } from "@fuyu/plugin-services";
import { attachWindowHostServices } from "../../../src/desktop/ui/features/plugin-kernel/hostServicesProxy.ts";

function makeWindowServicesLayer() {
  const raw = createWindowServices();
  let layers = [];
  const settle = () => raw.attach(layers[layers.length - 1] ?? null);
  return {
    raw,
    attach(proxy) {
      if (proxy === null) {
        layers = [];
        settle();
        return () => undefined;
      }
      layers = [...layers.filter((item) => item !== proxy), proxy];
      settle();
      return () => {
        layers = layers.filter((item) => item !== proxy);
        settle();
      };
    },
  };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

test("attachWindowHostServices yields local translatorV1 when host exposes a third-party replaces provider and restores on disconnect", async () => {
  const table = makeWindowServicesLayer();
  const calls = [];
  let closed = 0;
  let captured = null;

  table.raw.provide(
    translatorV1,
    {
      translate: async ({ text }) => ({ text: `local:${text}`, engine: "builtin" }),
      rewrite: async ({ text }) => ({ text: `local:${text}` }),
      engines: async () => [{ id: "builtin", name: "Built-in" }],
    },
    { owner: "ai-services" },
  );

  const client = table.raw.get(translatorV1);
  assert.deepEqual(await client.translate({ text: "hello" }), { text: "local:hello", engine: "builtin" });

  const detach = attachWindowHostServices("translation", {
    getConnection: async () => ({ enabled: true, port: 4321, token: "tok" }),
    services: table,
    connect: (options) => {
      captured = options;
      return {
        call: async (method, params) => {
          calls.push({ method, params });
          if (method === "service.call" && params?.service === "translator/v1" && params?.method === "translate") {
            return { text: `plugin:${params.params.text}`, engine: "@acme/deepl" };
          }
          return true;
        },
        close: () => {
          closed += 1;
        },
      };
    },
  });

  await flush();
  assert.equal(captured?.window, "translation");
  assert.deepEqual(await captured.resolve(), { port: 4321, token: "tok" });

  captured.onSnapshot(
    {
      services: [{ name: "translator/v1", plugin: "@acme/deepl", methods: ["translate", "rewrite", "engines"], events: [] }],
    },
    { seq: 1, fresh: true },
  );

  assert.equal(table.raw.has("translator/v1"), true);
  assert.deepEqual(await client.translate({ text: "hello" }), { text: "plugin:hello", engine: "@acme/deepl" });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].params.service, "translator/v1");

  captured.onEvent("services", [{ name: "translator/v1", plugin: "ai-services", methods: ["translate", "rewrite", "engines"], events: [] }]);
  assert.deepEqual(await client.translate({ text: "again" }), { text: "local:again", engine: "builtin" });

  captured.onEvent("services", [{ name: "translator/v1", plugin: "@acme/deepl", methods: ["translate", "rewrite", "engines"], events: [] }]);
  assert.deepEqual(await client.translate({ text: "remote" }), { text: "plugin:remote", engine: "@acme/deepl" });

  detach();
  assert.equal(closed, 1);
  assert.deepEqual(await client.translate({ text: "after" }), { text: "local:after", engine: "builtin" });
});

test("attachWindowHostServices skips connecting when host is disabled or unmounted before resolving", async () => {
  const table = makeWindowServicesLayer();
  let connected = 0;

  const offDisabled = attachWindowHostServices("screenshot", {
    getConnection: async () => ({ enabled: false, port: null, token: null }),
    services: table,
    connect: () => {
      connected += 1;
      return { call: async () => null, close: () => undefined };
    },
  });
  await flush();
  assert.equal(connected, 0);
  offDisabled();

  let resolveConn;
  const offEarly = attachWindowHostServices("screenshot", {
    getConnection: () => new Promise((resolve) => (resolveConn = resolve)),
    services: table,
    connect: () => {
      connected += 1;
      return { call: async () => null, close: () => undefined };
    },
  });
  offEarly();
  resolveConn({ enabled: true, port: 5000, token: "late" });
  await flush();
  assert.equal(connected, 0);
});
