import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { bundleShots, findBrowser, findSample, servePreview } from "../../../packages/plugin-cli/src/index.mjs";
import { appStyles } from "../../../packages/plugin-cli/src/preview.mjs";
import { withBrowser } from "../../../packages/plugin-cli/src/shots/browser.mjs";
import { tryPage } from "../../../packages/plugin-cli/src/shots/try.mjs";

const HELLO = fileURLToPath(new URL("../../../packages/plugin-cli/test/fixtures/hello", import.meta.url));

const HOST = `import { defineService } from "@fuyu/plugin-base/services";
const storeV1 = defineService("ann.store/v1", { methods: { load: true }, events: { changed: true } });
export const name = "@someone/fuyu-hello";
export const inject = ["clients", "ann.store/v1"];
export function apply(ctx: any) {
  const store = ctx.services.get(storeV1);
  let count = 0;
  const set = (value: { count: number }) => {
    count = value.count;
    ctx.clients.publish("count", count);
  };
  void store.load().then(set);
  store.on("changed", set);
  ctx.clients.handle("count", () => count);
  ctx.clients.handle("bump", (_params: unknown, caller: { window: string }) => {
    count += 1;
    ctx.clients.publish("count", count);
    return { count, window: caller.window };
  });
}
`;

const ISLAND = `import { useEffect, useState } from "react";
export default function apply(ctx: any) {
  function Page() {
    const [count, setCount] = useState<number | null>(null);
    useEffect(() => {
      void ctx.host.call("count").then(setCount);
      return ctx.host.on("count", setCount);
    }, []);
    return <div><span data-count>{count === null ? "none" : String(count)}</span><button data-bump onClick={() => void ctx.host.call("bump")}>+</button></div>;
  }
  ctx.slots.add("island.page/v1", { id: "page", title: "Hello", component: Page });
}
`;

const WINDOW = `export default function apply(ctx: any) {
  ctx.slots.add("plugin-window.view/v1", { id: "hud", windowId: "hud", title: { "zh-CN": "小窗", en: "HUD" }, component: ({ windowId, title }: { windowId: string; title: string }) => <p data-window>{windowId} {title}</p> });
}
`;

const SAMPLE = `export default {
  now: "2031-05-01T09:00:00Z",
  host: { calls: { count: 1 } },
  services: { "ann.store/v1": { calls: { load: { count: 3 } }, events: [{ event: "changed", data: { count: 5 } }] } },
};
`;

const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-preview-host-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let next = 0;

function plugin() {
  const dir = join(scratch, `${++next}`, "probe");
  cpSync(HELLO, dir, { recursive: true });
  writeFileSync(join(dir, "src", "host.ts"), HOST);
  writeFileSync(join(dir, "src", "island.tsx"), ISLAND);
  writeFileSync(join(dir, "src", "window.tsx"), WINDOW);
  mkdirSync(join(dir, "shots"));
  writeFileSync(join(dir, "shots", "sample.ts"), SAMPLE);
  const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  pkg.fuyu.client = { island: "dist/island.js", "plugin-window": "dist/window.js" };
  pkg.fuyu.inject = { required: ["clients", "ann.store/v1"] };
  pkg.fuyu.slots = ["island.page/v1", "plugin-window.view/v1"];
  writeFileSync(join(dir, "package.json"), JSON.stringify(pkg));
  return dir;
}

function browser() {
  try {
    return findBrowser();
  } catch {
    return null;
  }
}

async function readEvents(url, until) {
  const response = await fetch(url);
  assert.equal(response.headers.get("access-control-allow-origin"), "*");
  const reader = response.body.getReader();
  return {
    async next() {
      let text = "";
      while (!until(text)) text += new TextDecoder().decode((await reader.read()).value);
      return text;
    },
    cancel: () => reader.cancel(),
  };
}

test("preview --host runs the host code with the sample's services as fakes, and relays calls and messages over 127.0.0.1", async () => {
  const dir = plugin();
  const logs = [];
  const session = await servePreview(dir, { host: true, debounceMs: 20, onHostLog: (entry) => logs.push(entry) });
  try {
    assert.equal(session.host.status().state, "running", JSON.stringify(logs));
    const html = await (await fetch(session.url)).text();
    assert.match(html, /data-hosted="true"/);
    assert.match(html, /with the host code running/);
    const call = (body) => fetch(`${session.url}host/call`, { method: "POST", headers: { "content-type": "text/plain" }, body: JSON.stringify(body) }).then((response) => response.json());
    assert.deepEqual(await call({ method: "count" }), { result: 5 }, "load answered 3, then the sample's changed event set 5");
    const events = await readEvents(`${session.url}host/events`, (text) => text.includes('"topic":"count"'));
    assert.deepEqual(await call({ window: "plugin-window", method: "bump" }), { result: { count: 6, window: "plugin-window" } });
    assert.match(await events.next(), /data: \{"topic":"count","data":6\}/);
    await events.cancel();
    const missing = await call({ method: "nothing" });
    assert.equal(typeof missing.error?.code, "string");
  } finally {
    await session.close();
  }
  assert.equal(session.host, null, "close stops the host");
});

test("in a browser the board draws the plugin window, and with a host the page's clicks reach the host code", async (t) => {
  if (!browser()) return t.skip("no Chrome, Edge or Chromium on this machine");
  const dir = plugin();
  const bundled = await bundleShots({ dir, client: join(dir, "src", "island.tsx"), pluginWindow: join(dir, "src", "window.tsx"), sample: findSample(dir), plugin: "@someone/fuyu-hello", mode: "preview" });
  const file = join(dir, "board.html");
  writeFileSync(file, tryPage({ ...bundled, plugin: "@someone/fuyu-hello", appCss: await appStyles() }));
  const session = await servePreview(dir, { host: true, debounceMs: 20 });
  try {
    await withBrowser(async (page) => {
      await page.open(`${pathToFileURL(file).href}#theme=light&locale=en`);
      const state = JSON.parse(await page.until("window.__fuyuShots ? JSON.stringify(window.__fuyuShots) : null", "the board"));
      assert.deepEqual(state.slots, ["island.page/v1", "plugin-window.view/v1"]);
      assert.equal(await page.evaluate("document.querySelector('[data-window]').textContent"), "hud HUD");
      assert.equal(await page.evaluate("document.querySelector('.fuyu-shot__titlebar span').textContent"), "HUD · @someone/fuyu-hello");
      await page.until("document.querySelector('[data-count]')?.textContent === '1' || null", "the sample's answer without a host");

      await page.open(`${pathToFileURL(file).href}?hosted#theme=light&locale=en&host=${encodeURIComponent(session.url.replace(/\/$/, ""))}`);
      await page.until("document.querySelector('[data-count]')?.textContent === '5' || null", "the host's answer");
      await page.evaluate("document.querySelector('[data-bump]').click()");
      await page.until("document.querySelector('[data-count]')?.textContent === '6' || null", "the count the host published after the click");
    });
  } finally {
    await session.close();
  }
});
