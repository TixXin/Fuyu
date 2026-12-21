import assert from "node:assert/strict";
import { test } from "node:test";
import { act, createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createLoader } from "@fuyu/plugin-base/client";
import { createSlots, sanitizeSlotProps, SlotError } from "@fuyu/plugin-base/client/slots";
import { installDom, loadReactDomClient } from "../src/testing/dom.mjs";

const View = ({ cardId }) => createElement("span", null, cardId ?? "ok");
const failsWith = (code) => (error) => error instanceof SlotError && error.code === code;

test("waiting room holds early contributions, replays on define, collapses on host disable/undefine, and restores on re-enable", () => {
  const slots = createSlots({});
  assert.throws(() => slots.add("not-a-slot", { id: "x", component: View }, "@bob/card"), failsWith("bad-name"));

  const heard = [];
  slots.subscribe((name) => heard.push(name));

  const disposeFirst = slots.add("alice.cards/v1", { id: "first", order: 2, component: View }, "@bob/card");
  const disposeSecond = slots.add("alice.cards/v1", { id: "second", order: 1, component: View }, "@carol/card");
  const disposeExcess = slots.add("alice.cards/v1", { id: "excess", order: 3, component: View }, "@bob/card");
  assert.deepEqual(slots.items("alice.cards/v1"), []);

  const undefine = slots.define("alice.cards/v1", {
    surface: "plugin-window",
    owner: "@alice/deck",
    kind: "list",
    perPlugin: 1,
    props: ["cardId"],
  });

  assert.equal(slots.rule("alice.cards/v1").surface, "plugin-window");
  assert.equal(slots.rule("alice.cards/v1").owner, "@alice/deck");
  assert.deepEqual(slots.names("plugin-window"), ["alice.cards/v1"]);
  assert.deepEqual(slots.names("island"), []);
  assert.deepEqual(
    slots.items("alice.cards/v1").map((item) => item.id),
    ["second", "first"],
  );
  assert.ok(heard.includes("alice.cards/v1"));

  slots.setDisabledOwners(["@alice/deck"]);
  assert.deepEqual(slots.items("alice.cards/v1"), []);

  slots.setDisabledOwners([]);
  assert.deepEqual(
    slots.items("alice.cards/v1").map((item) => item.id),
    ["second", "first"],
  );

  undefine();
  assert.equal(slots.rule("alice.cards/v1"), undefined);
  assert.deepEqual(slots.items("alice.cards/v1"), []);

  disposeSecond();

  const undefineAgain = slots.define("alice.cards/v1", {
    surface: "plugin-window",
    owner: "@alice/deck",
    kind: "list",
    perPlugin: 2,
    props: ["cardId"],
  });
  assert.deepEqual(
    slots.items("alice.cards/v1").map((item) => item.id),
    ["first", "excess"],
  );

  disposeFirst();
  disposeExcess();
  assert.deepEqual(slots.items("alice.cards/v1"), []);
  undefineAgain();
});

test("sanitizeSlotProps filters strictly by allowlist and blocks prototype keys", () => {
  const raw = Object.assign(Object.create({ inherited: "leak" }), {
    cardId: "c-1",
    width: 320,
    secretToken: "do-not-leak",
    undefValue: undefined,
  });
  const filtered = sanitizeSlotProps(raw, ["cardId", "width", "undefValue", "__proto__", "constructor", "prototype"]);
  assert.deepEqual(filtered, { cardId: "c-1", width: 320 });
  assert.equal("secretToken" in filtered, false);
  assert.equal("inherited" in filtered, false);
});

test("host and contributor plugins complete full lifecycle in both startup orders with props filtering, error boundary, and private state isolation", async () => {
  const registry = createSlots({});
  const receivedProps = [];
  const boundaryErrors = [];
  let hostHandle = null;

  const contributorModule = {
    default(ctx) {
      const privateState = { token: "contributor-secret" };
      ctx.slots.add("alice.cards/v1", {
        id: "bob-card",
        sizes: ["s", "m"],
        privateState,
        secretFn: () => privateState.token,
        component(props) {
          receivedProps.push(props);
          return createElement("article", { "data-card": props.cardId }, `w:${props.width}`);
        },
      });
    },
  };

  const crashingModule = {
    default(ctx) {
      ctx.slots.add("alice.cards/v1", {
        id: "boom-card",
        sizes: ["s"],
        component() {
          throw new Error("contributor crash");
        },
      });
    },
  };

  const hostModule = {
    default(ctx) {
      hostHandle = ctx.slots.define("alice.cards/v1");
    },
  };

  const modules = {
    "bob/window.js": contributorModule,
    "mallory/window.js": crashingModule,
    "alice/window.js": hostModule,
  };

  const bobEntry = {
    id: "@bob/card#window",
    plugin: "@bob/card",
    window: "plugin-window",
    path: "bob/window.js",
    version: "1",
  };
  const malloryEntry = {
    id: "@mallory/boom#window",
    plugin: "@mallory/boom",
    window: "plugin-window",
    path: "mallory/window.js",
    version: "1",
  };
  const aliceEntry = {
    id: "@alice/deck#window",
    plugin: "@alice/deck",
    window: "plugin-window",
    path: "alice/window.js",
    version: "1",
    slotPoints: {
      "alice.cards/v1": {
        surface: "plugin-window",
        kind: "list",
        perPlugin: 4,
        accepts: ["view", "react"],
        meta: {
          type: "object",
          properties: {
            sizes: { type: "array", items: { type: "string" } },
          },
        },
        props: ["cardId", "width"],
        permission: null,
      },
    },
  };

  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async (url) => {
      const key = Object.keys(modules).find((k) => url.includes(k));
      return modules[key];
    },
  });

  await loader.sync([bobEntry, malloryEntry]);
  assert.deepEqual(registry.items("alice.cards/v1"), []);

  await loader.sync([bobEntry, malloryEntry, aliceEntry]);
  assert.ok(hostHandle);
  assert.equal(hostHandle.active, true);

  const listed = hostHandle.list();
  assert.equal(listed.length, 2);
  const bobListed = listed.find((entry) => entry.id === "bob-card");
  assert.equal(bobListed.plugin, "@bob/card");
  assert.deepEqual(bobListed.meta, { sizes: ["s", "m"] });
  assert.equal("component" in bobListed, false);
  assert.equal("privateState" in bobListed, false);
  assert.equal("secretFn" in bobListed, false);

  const elements = hostHandle.render({
    props: { cardId: "deck-1", width: 280, hostInternalSecret: "never-pass" },
    onError: (failure) => boundaryErrors.push(failure),
  });
  for (const el of elements) {
    assert.equal(Object.isFrozen(el), true);
    assert.deepEqual(Object.keys(el.props), []);
  }

  const [goodElement] = hostHandle.render({
    id: "bob-card",
    props: { cardId: "deck-1", width: 280, hostInternalSecret: "never-pass" },
  });
  const html = renderToStaticMarkup(goodElement);
  assert.match(html, /data-slot="alice\.cards\/v1"/);
  assert.match(html, /data-plugin="@bob\/card"/);
  assert.match(html, /<article data-card="deck-1">w:280<\/article>/);
  assert.deepEqual(receivedProps, [{ cardId: "deck-1", width: 280 }]);

  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  await installDom();
  const { createRoot } = await loadReactDomClient();
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const prevError = console.error;
  console.error = () => {};
  try {
    await act(async () => {
      root.render(
        createElement(hostHandle.Slot, {
          props: { cardId: "deck-2", width: 300, hostInternalSecret: "never-pass" },
          onError: (failure) => boundaryErrors.push(failure),
        }),
      );
    });
    assert.match(container.innerHTML, /data-card="deck-2"/);
    assert.equal(boundaryErrors.length, 1);
    assert.equal(boundaryErrors[0].plugin, "@mallory/boom");
  } finally {
    console.error = prevError;
    await act(async () => {
      root.unmount();
    });
    container.remove();
  }

  await loader.sync([bobEntry, malloryEntry]);
  assert.equal(hostHandle.active, false);
  assert.deepEqual(registry.items("alice.cards/v1"), []);

  await loader.sync([bobEntry, malloryEntry, aliceEntry]);
  assert.equal(hostHandle.active, true);
  assert.equal(hostHandle.list().length, 2);

  await loader.stop();
});

test("ctx.slots.define blocks cross-scope or undeclared slotPoints in plugin window code", async () => {
  const registry = createSlots({});
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    checkFile: async () => {},
    importModule: async (url) => {
      if (url.includes("steal")) {
        return { default: (ctx) => ctx.slots.define("alice.cards/v1", { surface: "island" }) };
      }
      return { default: (ctx) => ctx.slots.define("bob.extra/v1", { surface: "island" }) };
    },
  });

  await loader.sync([
    { id: "@bob/steal#1", plugin: "@bob/steal", window: "island", path: "steal.js", version: "1" },
    {
      id: "@bob/undeclared#1",
      plugin: "@bob/undeclared",
      window: "island",
      path: "undeclared.js",
      version: "1",
      slotPoints: { "bob.declared/v1": { surface: "island", kind: "list", perPlugin: 2, accepts: ["react"], props: [], permission: null } },
    },
  ]);

  assert.equal(loader.status().get("@bob/steal#1").state, "failed");
  assert.equal(loader.status().get("@bob/undeclared#1").state, "failed");
  await loader.stop();
});
