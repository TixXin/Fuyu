import { FROZEN_CSS, SHELL_CSS, escapeScript, escapeStyle } from "./harness.mjs";

export const TRY_PARAMS_MARK = "<!--fuyu-try-params-->";

export const TRY_JS = `
import { mode, sample, shot } from "fuyu-shots:prelude";
import { createElement as h } from "react";
import { createRoot } from "react-dom/client";
import plugin from "fuyu-shots:client";
import settingsPlugin from "fuyu-shots:settings";
import windowPlugin from "fuyu-shots:window";
import { ALERT_SLOT, Alert, BAR_SLOT, Bar, Boundary, NOTICE_SLOT, Notice, PAGE_SLOT, Page, PluginWindow, SETTINGS_SLOT, Settings, WINDOW_SLOT, applyOf, createWorld, settle } from "fuyu-shots:core";

const TEXT = {
  "zh-CN": {
    missing: (name) => "示例数据里没有接这个操作：" + name,
    settings: "在浮屿里，这里会打开插件的设置",
    open: "在浮屿里，这里会打开插件的岛上页面",
    collapse: "在浮屿里，这里会收起岛",
    failed: "插件的岛上部分出错了：",
    settingsFailed: "插件的设置部分出错了：",
    windowFailed: "插件的独立窗口部分出错了：",
    nothing: "这个插件没有岛上页面，也没有收起条上的项。",
    empty: "这个插件没有能预览的界面：岛上页面、收起条、提醒、通知横条、设置分节和独立窗口都没有。",
    labels: { [BAR_SLOT]: "收起条", [ALERT_SLOT]: "提醒：收起条上，刘海两翼", [NOTICE_SLOT]: "通知横条", [PAGE_SLOT]: "岛上页面", [SETTINGS_SLOT]: "设置窗口：插件详情的「设置」标签", [WINDOW_SLOT]: "独立窗口（ctx.windows 打开的）" },
  },
  en: {
    missing: (name) => "The sample data does not answer " + name,
    settings: "In Fuyu, this opens the plugin's settings",
    open: "In Fuyu, this opens the plugin's island page",
    collapse: "In Fuyu, this collapses the island",
    failed: "The plugin's island part failed: ",
    settingsFailed: "The plugin's settings part failed: ",
    windowFailed: "The plugin's window part failed: ",
    nothing: "This plugin has no island page and no item on the collapsed bar.",
    empty: "This plugin has nothing to preview: no island page, collapsed item, alert, notice, settings section or plugin window.",
    labels: { [BAR_SLOT]: "Collapsed bar", [ALERT_SLOT]: "Alert: on the collapsed bar, on the notch wings", [NOTICE_SLOT]: "Notice strip", [PAGE_SLOT]: "Island page", [SETTINGS_SLOT]: "Settings window: the Settings tab of the plugin's details", [WINDOW_SLOT]: "Plugin windows (opened with ctx.windows)" },
  },
};
const ISLAND_SLOTS = [BAR_SLOT, ALERT_SLOT, NOTICE_SLOT, PAGE_SLOT];
const VIEWS = { [BAR_SLOT]: Bar, [ALERT_SLOT]: Alert, [NOTICE_SLOT]: Notice, [PAGE_SLOT]: Page, [WINDOW_SLOT]: PluginWindow };
const text = TEXT[shot.locale] ?? TEXT.en;
const data = sample && typeof sample === "object" ? sample : {};
let hide = null;

function toast(message) {
  if (!mode.live) return;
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

const world = createWorld(data, { live: mode.live, host: mode.live ? shot.host : null, onMissing: (name) => toast(text.missing(name)), onNote: (key) => toast(text[key]) });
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

function tryEntries() {
  const pick = (slot) => world.registered.find(({ name, item }) => name === slot && (!shot.id || shot.slot !== slot || item.id === shot.id));
  return (shot.slot ? [shot.slot] : [BAR_SLOT, PAGE_SLOT]).map(pick).filter(Boolean);
}

function boardGroups() {
  const of = (window, slot) => world.registered.filter((entry) => entry.window === window && entry.name === slot);
  const groups = ISLAND_SLOTS.map((slot) => ({ slot, entries: of("island", slot) }));
  groups.push({ slot: SETTINGS_SLOT, entries: of("settings", SETTINGS_SLOT) });
  groups.push({ slot: WINDOW_SLOT, entries: of("plugin-window", WINDOW_SLOT) });
  const known = new Set([...ISLAND_SLOTS, SETTINGS_SLOT, WINDOW_SLOT]);
  const customNames = [...new Set(world.registered.map((entry) => entry.name).filter((name) => !known.has(name)))];
  for (const slot of customNames) {
    groups.push({ slot, entries: world.registered.filter((entry) => entry.name === slot) });
  }
  return groups.filter((group) => group.entries.length > 0);
}

function boardView(groups, onError, onSettingsError, onWindowError) {
  return groups.map(({ slot, entries }) =>
    h(
      "div",
      { key: slot, className: "fuyu-try__group", "data-board": slot },
      h("p", { className: "fuyu-try__label" }, text.labels[slot] ?? slot),
      slot === SETTINGS_SLOT ? h(Settings, { items: entries, onError: onSettingsError }) : entries.map((entry, index) => h(Boundary, { key: index, onError: slot === WINDOW_SLOT ? onWindowError : onError }, h(VIEWS[slot] ?? Bar, { item: entry.item }))),
    ),
  );
}

async function start(present, exported, window, failed) {
  if (!present) return true;
  const apply = applyOf(exported);
  if (!apply) {
    fail(failed + "the " + window + " entry does not export a plugin");
    return false;
  }
  await apply(world.windowCtx(window));
  return true;
}

async function main() {
  if (!(await start(mode.island, plugin, "island", text.failed))) return;
  if (mode.board && !(await start(mode.settings, settingsPlugin, "settings", text.settingsFailed))) return;
  if (mode.board && !(await start(mode.pluginWindow, windowPlugin, "plugin-window", text.windowFailed))) return;
  const groups = mode.board ? boardGroups() : null;
  const entries = mode.board ? null : tryEntries();
  if (mode.board ? groups.length === 0 : entries.length === 0) return fail(mode.board ? text.empty : text.nothing);
  const stage = document.getElementById("stage");
  if (shot.theme === "light") stage.classList.add("island-light");
  let failure = null;
  const failWith = (prefix) => (error) => {
    failure = String(error?.message ?? error);
    fail(prefix + failure);
  };
  const onError = failWith(text.failed);
  const children = mode.board ? boardView(groups, onError, failWith(text.settingsFailed), failWith(text.windowFailed)) : entries.map((entry) => h(Boundary, { key: entry.name, onError }, entry.name === PAGE_SLOT ? h(Page, { item: entry.item }) : h(Bar, { item: entry.item })));
  createRoot(stage).render(h("div", { className: "fuyu-try" + (mode.board ? " fuyu-try--board" : "") }, children));
  const slots = mode.board ? groups.map((group) => group.slot) : entries.map((entry) => entry.name);
  if (!mode.live) {
    await settle(stage);
    world.deliver();
    await document.fonts.ready;
    const settled = await settle(stage);
    if (failure) return;
    const box = stage.getBoundingClientRect();
    return report({ state: "ready", slots, settled, rect: { x: box.x, y: box.y, width: box.width, height: box.height } });
  }
  await new Promise((done) => setTimeout(done, 0));
  world.deliver();
  if (typeof data.live === "function") data.live(world.demo);
  new ResizeObserver(fit).observe(stage);
  fit();
  if (!failure) report({ state: "ready", slots });
}

main().catch((error) => fail(text.failed + String(error?.message ?? error)));
`;

export const TRY_CSS = `
html { background: #1c1d21; }
html[data-theme="light"] { background: #dfe1e6; }
body { user-select: text; }
#stage { padding: 16px; }
.fuyu-try { display: flex; flex-direction: column; align-items: flex-start; gap: 16px; }
.fuyu-try__group { display: grid; justify-items: start; gap: 8px; max-width: 100%; }
.fuyu-try__label { margin: 0; color: var(--text-3); font: 600 12px/1.4 var(--font-ui); }
.fuyu-try__toast { position: fixed; left: 50%; bottom: 14px; transform: translateX(-50%); max-width: calc(100% - 32px); padding: 7px 14px; border-radius: 999px; color: var(--color-text); background: var(--island-fill); box-shadow: 0 4px 18px rgba(0, 0, 0, 0.28), inset 0 0 0 1px var(--color-white-a12); font: 12.5px/1.4 var(--font-ui); }
.fuyu-try__error { margin: 16px; padding: 10px 14px; border-radius: 12px; color: var(--usage-danger); background: var(--island-fill); font: 12.5px/1.5 var(--font-ui); white-space: pre-wrap; }
[hidden] { display: none !important; }
`;

export function tryPage({ js, css, plugin, title = "", appCss = "", frozen = false }) {
  return [
    '<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">',
    `<title>${title.replace(/[<>&"]/g, "")}</title>`,
    TRY_PARAMS_MARK,
    `<style>${escapeStyle(appCss)}${escapeStyle(SHELL_CSS)}${escapeStyle(TRY_CSS)}${frozen ? FROZEN_CSS : ""}</style>`,
    `<style data-fuyu-plugin=${JSON.stringify(plugin)}>${escapeStyle(css)}</style>`,
    '</head><body><div id="stage" class="stage"></div><p id="error" class="fuyu-try__error" role="alert" hidden></p><div id="toast" class="fuyu-try__toast" role="status" hidden></div>',
    `<script>${escapeScript(js)}</script>`,
    "</body></html>\n",
  ].join("");
}
