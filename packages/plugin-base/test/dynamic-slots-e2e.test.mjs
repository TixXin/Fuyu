import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { test } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createLoader } from "@fuyu/plugin-base/client";
import { createSlots } from "@fuyu/plugin-base/client/slots";
import { startHost } from "@fuyu/plugin-base/host";

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function until(predicate, timeoutMs = 5000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (predicate()) return true;
    await sleep(25);
  }
  return Boolean(predicate());
}

test("end-to-end startHost + window loader pair runs contributor-first, host disable/re-enable, and dormant surface matching", async () => {
  const rootDir = mkdtempSync(join(tmpdir(), "fuyu-e2e-slot-points-"));
  const dataDir = join(rootDir, "data");
  const appDir = join(rootDir, "app");
  mkdirSync(dataDir, { recursive: true });
  mkdirSync(appDir, { recursive: true });

  const writePkg = (folder, pkg, files) => {
    const root = join(appDir, folder);
    mkdirSync(root, { recursive: true });
    writeFileSync(join(root, "package.json"), `${JSON.stringify(pkg, null, 2)}\n`);
    writeFileSync(join(root, "icon.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="#4aa8ff"/></svg>\n');
    for (const [rel, text] of Object.entries(files)) {
      writeFileSync(join(root, rel), text);
    }
    return root;
  };

  writePkg(
    "alice-deck",
    {
      name: "@alice/deck",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:alice/deck",
      engines: { fuyu: ">=0.3.19-beta.6" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "卡组基座", en: "Deck Base" },
        description: { "zh-CN": "提供卡片插槽", en: "Provides card slot" },
        icon: "icon.svg",
        categories: ["utilities"],
        client: { "plugin-window": "window.mjs" },
        slotPoints: {
          "alice.cards/v1": {
            surface: "plugin-window",
            kind: "list",
            perPlugin: 4,
            accepts: ["view", "react"],
            props: ["cardId"],
            permission: null,
          },
        },
      },
    },
    {
      "window.mjs": `export default function apply(ctx) {
  const slot = ctx.slots.define("alice.cards/v1");
  globalThis.__testAliceSlot = slot;
}
`,
    },
  );

  writePkg(
    "bob-card",
    {
      name: "@bob/card",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:bob/card",
      engines: { fuyu: ">=0.3.19-beta.6" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "Bob 卡片", en: "Bob Card" },
        description: { "zh-CN": "贡献卡片", en: "Contributes card" },
        icon: "icon.svg",
        categories: ["utilities"],
        enhances: { "@alice/deck": "^1.0.0" },
        client: { "plugin-window": "window.mjs" },
        slots: ["alice.cards/v1"],
      },
    },
    {
      "window.mjs": `export default function apply(ctx) {
  ctx.slots.add("alice.cards/v1", {
    id: "bob",
    component: (props) => globalThis.__testH("b", { "data-bob": props.cardId, "data-leaked": String("secret" in props) }, "BobCard"),
  });
}
`,
    },
  );

  writePkg(
    "carol-dormant",
    {
      name: "@carol/dormant",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:carol/dormant",
      engines: { fuyu: ">=0.3.19-beta.6" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "休眠卡", en: "Dormant Card" },
        description: { "zh-CN": "按需唤醒贡献", en: "Lazy contributor" },
        icon: "icon.svg",
        categories: ["utilities"],
        enhances: { "@alice/deck": "^1.0.0" },
        host: "host.mjs",
        client: { island: "island.mjs" },
        slots: ["alice.cards/v1"],
        commands: [{ id: "wake", title: { "zh-CN": "唤醒", en: "Wake" } }],
        activation: ["command:wake"],
      },
    },
    {
      "host.mjs": "export default function apply() {}\n",
      "island.mjs": "export default function apply() {}\n",
    },
  );

  const writeConfig = (aliceDisabled) => {
    const lines = [
      `- id: "@bob/card"`,
      `  source: dev`,
      `  path: ../app/bob-card`,
      `- id: "@carol/dormant"`,
      `  source: dev`,
      `  path: ../app/carol-dormant`,
      `- id: "@alice/deck"`,
      `  source: dev`,
      `  path: ../app/alice-deck`,
      ...(aliceDisabled ? [`  disabled: true`] : []),
      "",
    ];
    writeFileSync(join(dataDir, "plugins.yml"), lines.join("\n"));
  };

  writeConfig(true);
  globalThis.__testH = createElement;
  let host = null;
  let loader = null;
  let importNonce = 0;
  const stateOf = (id) => host.status().find((item) => item.id === id)?.state;
  try {
    host = await startHost({ dir: dataDir, watch: true, memorySampling: false, enableWorkerPool: false });
    await host.settle();
    assert.ok(await until(() => stateOf("@bob/card") === "running" && stateOf("@alice/deck") === "disabled"));

    const registry = createSlots({});
    const folderMap = { "@alice/deck": "alice-deck", "@bob/card": "bob-card", "@carol/dormant": "carol-dormant" };
    loader = createLoader({
      registry,
      base: "fuyu-test://local",
      checkFile: async () => {},
      importModule: (url) => {
        const clean = url.replace(/^fuyu-test:\/\/local\/dev\//, "").split("?")[0];
        const parts = clean.split("/");
        const pluginId = `${parts[0]}/${parts[1]}`;
        const relFile = parts.slice(2).join("/");
        return import(`${pathToFileURL(join(appDir, folderMap[pluginId], relFile)).href}?n=${++importNonce}`);
      },
    });

    await loader.sync(host.clients("plugin-window"));
    assert.equal(loader.status().get("@bob/card#plugin-window")?.state, "running");
    assert.deepEqual(registry.items("alice.cards/v1"), []);

    writeConfig(false);
    assert.ok(await until(() => stateOf("@alice/deck") === "running"));
    assert.ok(Object.hasOwn(host.slotPoints(), "alice.cards/v1"));
    assert.deepEqual(
      host.dormantSlots("plugin-window").map((e) => e.plugin),
      ["@carol/dormant"],
    );

    await loader.sync(host.clients("plugin-window"));
    assert.equal(loader.status().get("@alice/deck#plugin-window")?.state, "running", JSON.stringify([...loader.status()]));
    assert.equal(registry.items("alice.cards/v1").length, 1);
    const rendered = renderToStaticMarkup(createElement(globalThis.__testAliceSlot.Slot, { props: { cardId: "c-9", secret: "hidden" } }));
    assert.match(rendered, /data-bob="c-9"/);
    assert.match(rendered, /data-leaked="false"/);

    writeConfig(true);
    assert.ok(await until(() => stateOf("@alice/deck") === "disabled"));
    await loader.sync(host.clients("plugin-window"));
    assert.deepEqual(registry.items("alice.cards/v1"), []);

    writeConfig(false);
    assert.ok(await until(() => stateOf("@alice/deck") === "running"));
    await loader.sync(host.clients("plugin-window"));
    assert.equal(registry.items("alice.cards/v1").length, 1);
  } finally {
    delete globalThis.__testAliceSlot;
    delete globalThis.__testH;
    await loader?.stop();
    await host?.stop();
    rmSync(rootDir, { recursive: true, force: true });
  }
});
