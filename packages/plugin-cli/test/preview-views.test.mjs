import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import {
  controlsBlock,
  createViewDocument,
  listBlock,
  metricBlock,
  stackBlock,
  viewAction,
} from "@fuyu/plugin-view";
import { PREVIEW_SURFACES, preview, run } from "../src/index.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-preview-views-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function makePlugin(name, extra = {}) {
  const dir = join(scratch, name);
  mkdirSync(join(dir, "shots"), { recursive: true });
  writeFileSync(
    join(dir, "package.json"),
    JSON.stringify(
      {
        name: `@someone/${name}`,
        version: "0.1.0",
        type: "module",
        fuyu: {
          displayName: { "zh-CN": "示例视图插件", en: "Sample View Plugin" },
          description: { "zh-CN": "声明式视图预览测试", en: "Declarative view preview test" },
          ...extra,
        },
      },
      null,
      2,
    ),
  );
  return dir;
}

test("preview renders fuyu-view/v1 multi-surface switcher and transparent downgrade warnings for --surface tray", async () => {
  const dir = makePlugin("tray-views");
  const sampleDoc = createViewDocument(
    stackBlock({
      direction: "vertical",
      children: [
        listBlock({
          searchBar: { placeholder: "搜书签" },
          items: Array.from({ length: 7 }, (_, i) => ({
            id: `b${i}`,
            title: { "zh-CN": `条目 ${i + 1}`, en: `Item ${i + 1}` },
            actions: [
              viewAction({
                id: "open",
                title: "Open",
                shortcut: "mod+o",
                dispatch: { kind: "command", command: "bookmarks.open" },
              }),
            ],
          })),
        }),
        metricBlock({ value: "7", label: "Total" }),
      ],
    }),
    { id: "bookmarks", title: { "zh-CN": "书签", en: "Bookmarks" }, staleAfterMs: 60_000 },
  );
  writeFileSync(join(dir, "shots", "views.json"), JSON.stringify(sampleDoc, null, 2));

  const res = await preview(dir, { surface: "tray", locale: "zh-CN", theme: "dark", island: false });
  assert.equal(res.surface, "tray");
  assert.equal(res.views.length, 1);

  const html = readFileSync(res.file, "utf8");
  assert.match(html, /data-preview="views"/);
  assert.match(html, /data-surface="tray"/);
  for (const surface of PREVIEW_SURFACES) {
    assert.ok(html.includes(`data-view-surface="${surface}"`), `missing switcher button for ${surface}`);
  }
  assert.match(html, /data-warning-code="stack-flattened"/);
  assert.match(html, /data-warning-code="items-truncated"/);
  assert.match(html, /data-warning-code="search-bar-omitted"/);
  assert.match(html, /data-warning-code="stale-after-omitted"/);
  assert.match(html, /Downgraded \(/);
});

test("preview CLI accepts --surface mobile with TypeScript shots/views.ts and rejects unknown surfaces", async () => {
  const dir = makePlugin("mobile-views");
  writeFileSync(
    join(dir, "shots", "views.ts"),
    `import { controlsBlock, createViewDocument, viewAction } from "fuyu-plugin/view";
export const views = [
  createViewDocument(
    controlsBlock({
      items: [
        {
          kind: "button",
          id: "lock",
          label: { "zh-CN": "锁屏", en: "Lock" },
          action: viewAction({ id: "lock", title: "Lock", destructive: true, dispatch: { kind: "callback", action: "lock" } }),
        },
        {
          kind: "slider",
          id: "vol",
          label: "Volume",
          value: 45,
          min: 0,
          max: 100,
          action: viewAction({ id: "vol", title: "Volume", dispatch: { kind: "callback", action: "setVolume" } }),
        },
      ],
    }),
    { id: "remote-controls", title: "Remote Controls", staleAfterMs: 120_000 },
  ),
];
`,
  );

  let stdout = "";
  let stderr = "";
  const io = {
    cwd: dir,
    stdout: { write: (chunk) => { stdout += chunk; } },
    stderr: { write: (chunk) => { stderr += chunk; } },
  };
  const code = await run(["preview", ".", "--surface", "mobile", "--locale", "en"], io);
  assert.equal(code, 0, stderr);
  assert.match(stdout, /wrote build[/\\]preview\.html/);

  const html = readFileSync(join(dir, "build", "preview.html"), "utf8");
  assert.match(html, /data-surface="mobile"/);
  assert.match(html, /safety: control/);
  assert.match(html, /Lossless/);

  let badStderr = "";
  const badCode = await run(["preview", ".", "--surface", "smartwatch"], {
    cwd: dir,
    stdout: { write: () => {} },
    stderr: { write: (chunk) => { badStderr += chunk; } },
  });
  assert.equal(badCode, 2);
  assert.match(badStderr, /--surface is command-palette/);
});
