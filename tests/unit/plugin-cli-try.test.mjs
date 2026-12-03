import assert from "node:assert/strict";
import { appendFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { TRY_PACKAGE_CSP, bundleShots, findBrowser, findSample, preview, servePreview, tryPackage } from "../../packages/plugin-cli/src/index.mjs";
import { withBrowser } from "../../packages/plugin-cli/src/shots/browser.mjs";
import { tryPage } from "../../packages/plugin-cli/src/shots/try.mjs";

const HELLO = fileURLToPath(new URL("../../packages/plugin-cli/test/fixtures/hello", import.meta.url));
const PAGE = "island.page/v1";
const BAR = "island.collapsed/v1";

const ISLAND = `import { useEffect, useState } from "react";

export default function apply(ctx: any) {
  const todos = ctx.services.get({ name: "todos/v1", methods: { list: {} }, events: { changed: {} } });
  function useCount() {
    const [count, setCount] = useState<number | null>(null);
    useEffect(() => {
      const off = ctx.host.on("count", setCount);
      ctx.host.call("count").then(setCount);
      return () => void off();
    }, []);
    return count;
  }
  function Page() {
    const count = useCount();
    const [todo, setTodo] = useState("");
    useEffect(() => {
      todos.list({}).then((list: { title: string }[]) => setTodo(list[0]?.title ?? ""));
    }, []);
    return (
      <div className="fuyu-try-probe">
        <span data-count>{count}</span>
        <span data-todo>{todo}</span>
        <span data-year>{new Date().getFullYear()}</span>
        <button data-add onClick={() => ctx.host.call("add")}>add</button>
        <button data-missing onClick={() => ctx.host.call("reset").catch(() => {})}>reset</button>
        <button data-settings onClick={() => ctx.settings.open()}>settings</button>
      </div>
    );
  }
  function Bar() {
    return <span data-bar>{useCount()} cups</span>;
  }
  ctx.slots.add("${PAGE}", { id: "probe", title: { "zh-CN": "试", en: "Try" }, component: Page });
  ctx.slots.add("${BAR}", { id: "probe-bar", component: Bar });
}
`;

const SAMPLE = `let count = 3;
export default {
  now: "2031-05-06T07:08:09",
  host: {
    calls: {
      count: () => count,
      add: (_params: unknown, demo: { publish(topic: string, data: unknown): void }) => {
        count += 1;
        demo.publish("count", count);
        return count;
      },
    },
  },
  services: { "todos/v1": { calls: { list: [{ title: "write the report" }] } } },
  live(demo: { every(ms: number, run: () => void): () => void }) {
    demo.every(100, () => {
      (globalThis as any).ticks = ((globalThis as any).ticks ?? 0) + 1;
    });
  },
};
`;

const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-try-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let next = 0;

function plugin({ island = ISLAND, sample = SAMPLE } = {}) {
  const dir = join(scratch, `${++next}`, "probe");
  cpSync(HELLO, dir, { recursive: true });
  writeFileSync(join(dir, "src", "island.tsx"), island);
  if (sample) {
    mkdirSync(join(dir, "shots"));
    writeFileSync(join(dir, "shots", "sample.ts"), sample);
  }
  return dir;
}

function browser() {
  try {
    return findBrowser();
  } catch {
    return null;
  }
}

test("the try page is one minified file that runs the island part on the sample, with time running", async () => {
  const dir = plugin();
  const shots = await bundleShots({ dir, client: join(dir, "src", "island.tsx"), sample: findSample(dir) });
  const tried = await bundleShots({ dir, client: join(dir, "src", "island.tsx"), sample: findSample(dir), mode: "try" });
  assert.ok(tried.js.length < shots.js.length / 2, `${tried.js.length} vs ${shots.js.length}`);
  assert.ok(tried.js.includes("write the report") && tried.js.includes("createRoot"), "the try page carries the sample and React");
  assert.ok(!tried.js.includes("__shared/react"), "React is bundled, not shared");
  await assert.rejects(bundleShots({ dir, client: join(dir, "src", "island.tsx"), sample: null, mode: "demo" }), /unknown page mode demo/);
});

test("preview puts the island in a sandboxed frame fed from data inside the page, and skips it without an island part", async () => {
  const result = await preview(plugin(), { theme: "light", locale: "en" });
  assert.equal(result.island, true);
  assert.deepEqual(result.warnings, []);
  const html = readFileSync(result.file, "utf8");
  assert.match(html, /<iframe class="fp-island__frame" title="Island preview" sandbox="allow-scripts" data-start="\{&quot;theme&quot;:&quot;light&quot;,&quot;locale&quot;:&quot;en&quot;\}"><\/iframe>/);
  const data = /<script type="application\/json" id="fp-try">([^<]*)<\/script>/.exec(html)[1];
  assert.match(JSON.parse(data), /^<!doctype html>.*<!--fuyu-try-params-->.*data-fuyu-plugin="@someone\/fuyu-hello"/s);
  assert.equal(html.split("<script>").length - 1, 1);

  const plain = plugin({ sample: null });
  const pkgFile = join(plain, "package.json");
  const pkg = JSON.parse(readFileSync(pkgFile, "utf8"));
  delete pkg.fuyu.client;
  writeFileSync(pkgFile, JSON.stringify(pkg));
  const none = await preview(plain);
  assert.equal(none.island, false);
  assert.doesNotMatch(readFileSync(none.file, "utf8"), /fp-island/);
});

test("an island part that does not build leaves a warning and the market part of the page", async () => {
  const result = await preview(plugin({ island: "export default function apply( {" }));
  assert.equal(result.island, false);
  assert.deepEqual(result.warnings.map((issue) => issue.code), ["preview:island"]);
  assert.match(result.warnings[0].message, /the island preview failed to build; .*island\.tsx:1/);
  assert.match(readFileSync(result.file, "utf8"), /data-preview="card"/);
});

test("in a browser the page and the bar share the sample: clicks answer, events arrive, misses show a note", async (t) => {
  if (!browser()) return t.skip("no Chrome, Edge or Chromium on this machine");
  const dir = plugin();
  const bundled = await bundleShots({ dir, client: join(dir, "src", "island.tsx"), sample: findSample(dir), mode: "try" });
  const file = join(dir, "try.html");
  writeFileSync(file, tryPage({ ...bundled, plugin: "@someone/probe" }));
  await withBrowser(async (page) => {
    await page.open(`${pathToFileURL(file).href}#theme=light&locale=en`);
    const state = JSON.parse(await page.until("window.__fuyuShots ? JSON.stringify(window.__fuyuShots) : null", "the try page"));
    assert.deepEqual(state.slots, [BAR, PAGE]);
    const read = (selector) => page.evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent ?? null`);
    await page.until("document.querySelector('[data-count]')?.textContent === '3' || null", "the first answer");
    assert.equal(await read("[data-todo]"), "write the report");
    assert.equal(await read("[data-year]"), "2031");
    assert.equal(await page.evaluate("document.documentElement.dataset.theme + ' ' + navigator.language"), "light en");
    await page.evaluate("document.querySelector('[data-add]').click()");
    await page.until("document.querySelector('[data-bar]')?.textContent === '4 cups' || null", "the bar after a click");
    await page.evaluate("document.querySelector('[data-missing]').click()");
    await page.until("document.getElementById('toast').hidden ? null : document.getElementById('toast').textContent", "the note");
    assert.equal(await read("#toast"), "The sample data does not answer reset");
    await page.evaluate("document.querySelector('[data-settings]').click()");
    await page.until("document.getElementById('toast').textContent.includes('settings') || null", "the settings note");
    const before = await page.evaluate("Date.now()");
    await page.until("(globalThis.ticks ?? 0) >= 3 || null", "the live hook");
    assert.ok((await page.evaluate("Date.now()")) > before, "time runs on from sample.now");
    assert.deepEqual(JSON.parse(await page.evaluate("JSON.stringify(window.__fuyuShots.unanswered)")), ["reset"]);
  });
});

test("servePreview serves the page on 127.0.0.1 and tells it to reload when the sample changes", async () => {
  const dir = plugin();
  const rebuilt = [];
  const session = await servePreview(dir, { debounceMs: 20, onRebuild: (current) => rebuilt.push(current) });
  try {
    assert.match(session.url, /^http:\/\/127\.0\.0\.1:\d+\/$/);
    const html = await (await fetch(session.url)).text();
    assert.match(html, /new EventSource\("\/events"\)/);
    assert.match(html, /fp-island__frame/);
    assert.equal((await fetch(`${session.url}elsewhere`)).status, 404);
    const events = await fetch(`${session.url}events`);
    const reader = events.body.getReader();
    appendFileSync(join(dir, "shots", "sample.ts"), "\n");
    let text = "";
    while (!text.includes("data: reload")) text += new TextDecoder().decode((await reader.read()).value);
    assert.equal(rebuilt.length, 1);
    await reader.cancel();
  } finally {
    await session.close();
  }
});

test("the try package is a page with no inline code that runs under its strict CSP, offline, from the address's theme and locale", async (t) => {
  const island = `import { Button, TextInput } from "fuyu-plugin/ui";\n${ISLAND}`
    .replace("<span data-bar>", '<span data-bar style={{ fontWeight: 600 }}>')
    .replace('<button data-add onClick={() => ctx.host.call("add")}>add</button>', '<Button className="probe-add" variant="primary" onClick={() => ctx.host.call("add")}>add</Button><TextInput label="Name" value="" />');
  const dir = plugin({ island });
  const built = await tryPackage(dir, { outDir: join(dir, "out") });
  assert.doesNotMatch(readFileSync(join(dir, "out", "try.js"), "utf8"), /__shared\/ui|__FUYU_SHARED__/);
  assert.match(readFileSync(join(dir, "out", "try.css"), "utf8"), /\.fuyu-ui-button/);
  assert.deepEqual(built.files, ["index.html", "try.js", "try.css"]);
  const html = readFileSync(join(dir, "out", "index.html"), "utf8");
  assert.doesNotMatch(html, /<script>|<style|\son[a-z]+=/i);
  assert.match(html, /<script src="\.\/try\.js"><\/script>/);
  assert.equal(built.csp, TRY_PACKAGE_CSP);
  assert.match(TRY_PACKAGE_CSP, /connect-src 'none'/);
  await assert.rejects(tryPackage(plugin({ sample: null })), /needs sample data in shots\/sample\.ts/);
  if (!browser()) return t.skip("no Chrome, Edge or Chromium on this machine");
  const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
  const server = createServer((request, response) => {
    const name = new URL(request.url, "http://x").pathname.slice(1) || "index.html";
    if (!built.files.includes(name)) return response.writeHead(404).end();
    response.writeHead(200, { "content-type": types[name.slice(name.lastIndexOf("."))], "content-security-policy": TRY_PACKAGE_CSP });
    response.end(readFileSync(join(dir, "out", name)));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  try {
    await withBrowser(async (page) => {
      await page.open(`http://127.0.0.1:${server.address().port}/index.html#theme=light&locale=en`);
      const state = JSON.parse(await page.until("window.__fuyuShots ? JSON.stringify(window.__fuyuShots) : null", "the try package"));
      assert.equal(state.state, "ready");
      assert.equal(await page.evaluate("document.documentElement.dataset.theme + ' ' + navigator.language"), "light en");
      await page.until("document.querySelector('[data-count]')?.textContent === '3' || null", "the first answer");
      assert.equal(await page.evaluate("getComputedStyle(document.querySelector('.probe-add')).display"), "inline-flex");
      assert.equal(await page.evaluate("document.querySelector('.fuyu-ui-field label')?.htmlFor === document.querySelector('.fuyu-ui-input')?.id"), true);
      await page.evaluate("document.querySelector('.probe-add').click()");
      await page.until("document.querySelector('[data-bar]')?.textContent === '4 cups' || null", "the bar after a click");
      assert.equal(await page.evaluate("getComputedStyle(document.querySelector('[data-bar]')).fontWeight"), "600");
      assert.equal(await page.evaluate("getComputedStyle(document.querySelector('.fuyu-shot--page')).borderRadius"), "32px");
      assert.equal(await page.evaluate("fetch('http://127.0.0.1:1/').then(() => 'reached', () => 'blocked')"), "blocked");
    });
  } finally {
    await new Promise((done) => server.close(done));
  }
});
