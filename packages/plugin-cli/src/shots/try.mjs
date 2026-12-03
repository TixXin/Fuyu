import { SHELL_CSS, escapeScript, escapeStyle } from "./harness.mjs";

export const TRY_PARAMS_MARK = "<!--fuyu-try-params-->";

export const TRY_JS = `
import { sample, shot } from "fuyu-shots:prelude";
import { createElement as h } from "react";
import { createRoot } from "react-dom/client";
import plugin from "fuyu-shots:client";
import { BAR_SLOT, Bar, Boundary, PAGE_SLOT, Page, applyOf, createWorld } from "fuyu-shots:core";

const TEXT = {
  "zh-CN": {
    missing: (name) => "示例数据里没有接这个操作：" + name,
    settings: "在浮屿里，这里会打开插件的设置",
    open: "在浮屿里，这里会打开插件的岛上页面",
    collapse: "在浮屿里，这里会收起岛",
    failed: "插件的岛上部分出错了：",
    nothing: "这个插件没有岛上页面，也没有收起条上的项。",
  },
  en: {
    missing: (name) => "The sample data does not answer " + name,
    settings: "In Fuyu, this opens the plugin's settings",
    open: "In Fuyu, this opens the plugin's island page",
    collapse: "In Fuyu, this collapses the island",
    failed: "The plugin's island part failed: ",
    nothing: "This plugin has no island page and no item on the collapsed bar.",
  },
};
const text = TEXT[shot.locale] ?? TEXT.en;
const data = sample && typeof sample === "object" ? sample : {};
let hide = null;

function toast(message) {
  const node = document.getElementById("toast");
  node.textContent = message;
  node.hidden = false;
  clearTimeout(hide);
  hide = setTimeout(() => {
    node.hidden = true;
  }, 3600);
}

function fit() {
  if (window.parent === window) return;
  const box = document.getElementById("stage").getBoundingClientRect();
  window.parent.postMessage({ fuyuTry: { width: Math.ceil(box.right + 16), height: Math.ceil(box.bottom + 16) } }, "*");
}

const world = createWorld(data, { live: true, onMissing: (name) => toast(text.missing(name)), onNote: (key) => toast(text[key]) });
const report = (value) => {
  window.__fuyuShots = {
    ...value,
    get unanswered() {
      return [...world.unanswered].sort();
    },
    get unansweredServices() {
      return [...world.unansweredServices].sort();
    },
  };
};

function fail(message) {
  const node = document.getElementById("error");
  node.textContent = message;
  node.hidden = false;
  report({ state: "failed", error: message });
  fit();
}

async function main() {
  const apply = applyOf(plugin);
  if (!apply) return fail(text.failed + "the island entry does not export a plugin");
  await apply(world.ctx);
  const pick = (slot) => world.registered.find(({ name, item }) => name === slot && (!shot.id || shot.slot !== slot || item.id === shot.id));
  const entries = (shot.slot ? [shot.slot] : [BAR_SLOT, PAGE_SLOT]).map(pick).filter(Boolean);
  if (entries.length === 0) return fail(text.nothing);
  const stage = document.getElementById("stage");
  if (shot.theme === "light") stage.classList.add("island-light");
  const onError = (error) => fail(text.failed + String(error?.message ?? error));
  createRoot(stage).render(
    h(
      "div",
      { className: "fuyu-try" },
      entries.map((entry) => h(Boundary, { key: entry.name, onError }, entry.name === PAGE_SLOT ? h(Page, { item: entry.item }) : h(Bar, { item: entry.item }))),
    ),
  );
  await new Promise((done) => setTimeout(done, 0));
  world.deliver();
  if (typeof data.live === "function") data.live(world.demo);
  new ResizeObserver(fit).observe(stage);
  fit();
  report({ state: "ready", slots: entries.map((entry) => entry.name) });
}

main().catch((error) => fail(text.failed + String(error?.message ?? error)));
`;

export const TRY_CSS = `
html { background: #1c1d21; }
html[data-theme="light"] { background: #dfe1e6; }
body { user-select: text; }
#stage { padding: 16px; }
.fuyu-try { display: flex; flex-direction: column; align-items: flex-start; gap: 16px; }
.fuyu-try__toast { position: fixed; left: 50%; bottom: 14px; transform: translateX(-50%); max-width: calc(100% - 32px); padding: 7px 14px; border-radius: 999px; color: var(--color-text); background: var(--island-fill); box-shadow: 0 4px 18px rgba(0, 0, 0, 0.28), inset 0 0 0 1px var(--color-white-a12); font: 12.5px/1.4 var(--font-ui); }
.fuyu-try__error { margin: 16px; padding: 10px 14px; border-radius: 12px; color: var(--usage-danger); background: var(--island-fill); font: 12.5px/1.5 var(--font-ui); white-space: pre-wrap; }
[hidden] { display: none !important; }
`;

export function tryPage({ js, css, plugin, title = "" }) {
  return [
    '<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">',
    `<title>${title.replace(/[<>&"]/g, "")}</title>`,
    TRY_PARAMS_MARK,
    `<style>${escapeStyle(SHELL_CSS)}${escapeStyle(TRY_CSS)}</style>`,
    `<style data-fuyu-plugin=${JSON.stringify(plugin)}>${escapeStyle(css)}</style>`,
    '</head><body><div id="stage" class="stage"></div><p id="error" class="fuyu-try__error" role="alert" hidden></p><div id="toast" class="fuyu-try__toast" role="status" hidden></div>',
    `<script>${escapeScript(js)}</script>`,
    "</body></html>\n",
  ].join("");
}
