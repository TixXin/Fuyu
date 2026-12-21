import { BAR_SLOT, PAGE_SIZE, PAGE_SLOT } from "./core.mjs";

export { BAR_SLOT, PAGE_SIZE, PAGE_SLOT };

export function preludeJs({ live = false, board = false, island = true, settings = false, pluginWindow = false, plugin = "" } = {}) {
  return `
import sample from "fuyu-shots:sample";

export const mode = ${JSON.stringify({ live, board, island, settings, pluginWindow })};

const given = globalThis.__fuyuTry && typeof globalThis.__fuyuTry === "object" ? globalThis.__fuyuTry : {};
const params = new URLSearchParams(location.hash.slice(1));
const read = (name) => (Object.hasOwn(given, name) ? String(given[name]) : params.get(name));
const number = (name) => (read(name) === null ? null : Number(read(name)));
export const shot = {
  list: params.has("list"),
  slot: read("slot"),
  id: read("id"),
  locale: read("locale") === "en" ? "en" : "zh-CN",
  theme: read("theme") === "light" ? "light" : "dark",
  size: read("size") === "narrow" ? "narrow" : "wide",
  width: number("width"),
  height: number("height"),
  host: /^https?:\\/\\/(?:127\\.0\\.0\\.1|localhost)(?::\\d+)?$/.test(read("host") ?? "") ? read("host") : null,
  plugin: ${JSON.stringify(plugin)},
};
Object.defineProperty(navigator, "language", { configurable: true, get: () => shot.locale });
Object.defineProperty(navigator, "languages", { configurable: true, get: () => [shot.locale] });
document.documentElement.lang = shot.locale;
document.documentElement.dataset.theme = shot.theme;
if (sample && sample.now !== undefined && sample.now !== null) {
  const RealDate = Date;
  const start = new RealDate(sample.now).getTime();
  if (Number.isNaN(start)) throw new Error("sample.now is not a date: " + String(sample.now));
  const readNow = typeof given.now === "function" ? given.now : () => RealDate.now();
  const offset = start - readNow();
  const now = ${live ? "() => readNow() + offset" : "() => start"};
  globalThis.Date = class extends RealDate {
    constructor(...args) {
      if (args.length === 0) super(now());
      else super(...args);
    }
    static now() {
      return now();
    }
  };
}
export { sample };
`;
}

export function uiKitJs({ css, js }) {
  return `import ${css};
import { createPortal } from "react-dom";
import * as kit from ${js};
kit.installPortal?.(createPortal);
export * from ${js};
`;
}

export const MAIN_JS = `
import { sample, shot } from "fuyu-shots:prelude";
import { createElement as h } from "react";
import { createRoot } from "react-dom/client";
import plugin from "fuyu-shots:client";
import { Bar, Boundary, PAGE_SLOT, Page, applyOf, createWorld, localized, settle } from "fuyu-shots:core";

const data = sample && typeof sample === "object" ? sample : {};
const world = createWorld(data);
const report = (value) => {
  window.__fuyuShots = { ...value, unanswered: [...world.unanswered].sort(), unansweredServices: [...world.unansweredServices].sort() };
};

async function main() {
  const apply = applyOf(plugin);
  if (!apply) return report({ state: "failed", error: "the island entry does not export a plugin (a function, or an object with apply)" });
  await apply(world.ctx);
  const items = world.registered.map(({ name, item }) => ({ slot: name, id: item.id, title: localized(item.title) }));
  if (shot.list) return report({ state: "listed", items, shots: Array.isArray(data.shots) ? data.shots : null });
  const entry = world.registered.find(({ name, item }) => name === shot.slot && (!shot.id || item.id === shot.id));
  if (!entry) return report({ state: "failed", error: "the plugin registered nothing in " + shot.slot + (shot.id ? ' with the id "' + shot.id + '"' : "") });
  const stage = document.getElementById("stage");
  if (shot.theme === "light") stage.classList.add("island-light");
  let failure = null;
  const onError = (error) => {
    failure = String(error?.message ?? error);
  };
  createRoot(stage).render(h(Boundary, { onError }, entry.name === PAGE_SLOT ? h(Page, { item: entry.item }) : h(Bar, { item: entry.item })));
  await settle(stage);
  world.deliver();
  await document.fonts.ready;
  const settled = await settle(stage);
  if (failure) return report({ state: "failed", error: "the component failed to render: " + failure });
  const shell = stage.querySelector(".fuyu-shot");
  const slot = stage.querySelector(".plugin-slot");
  const box = shell.getBoundingClientRect();
  report({ state: "ready", settled, empty: !slot || slot.childNodes.length === 0, rect: { x: box.x, y: box.y, width: box.width, height: box.height } });
}

main().catch((error) => report({ state: "failed", error: String(error?.message ?? error) }));
`;

export const SHELL_CSS = `
:root {
  color-scheme: dark;
  --font-ui: "Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, sans-serif;
  --radius-sm: 6px;
  --radius-md: 8px;
  --radius-lg: 10px;
  --radius-xl: 12px;
  --radius-pill: 999px;
  --space-xs: 4px;
  --space-sm: 6px;
  --space-md: 8px;
  --space-lg: 10px;
  --space-xl: 12px;
  --motion-fast: 120ms;
  --motion-base: 160ms;
  --motion-medium: 240ms;
  --motion-ease: cubic-bezier(0.2, 0.8, 0.2, 1);
  --motion-ease-out: cubic-bezier(0.22, 1, 0.36, 1);
  --color-white: #ffffff;
  --color-surface-dark: #111112;
  --color-focus-ring: rgba(143, 216, 255, 0.88);
  --text-1: rgba(248, 246, 240, 0.96);
  --text-2: rgba(248, 246, 240, 0.68);
  --text-3: rgba(248, 246, 240, 0.54);
  --color-text: #f8f6f0;
  --color-white-a06: rgba(255, 255, 255, 0.06);
  --color-white-a08: rgba(255, 255, 255, 0.08);
  --color-white-a10: rgba(255, 255, 255, 0.1);
  --color-white-a12: rgba(255, 255, 255, 0.12);
  --color-accent: #74d6ff;
  --color-on-accent: #06202c;
  --color-light-working: #34c759;
  --color-warning: #ffd166;
  --usage-danger: #ff7a7a;
  --island-fill: #030303;
  font-family: var(--font-ui);
  font-synthesis: none;
  text-rendering: optimizeLegibility;
  -webkit-font-smoothing: antialiased;
}
:root[data-theme="light"] {
  color-scheme: light;
  --text-1: rgba(24, 24, 30, 0.94);
  --text-2: rgba(24, 24, 30, 0.7);
  --text-3: rgba(24, 24, 30, 0.56);
  --color-text: #18181e;
  --color-white-a06: rgba(0, 0, 0, 0.05);
  --color-white-a08: rgba(0, 0, 0, 0.06);
  --color-white-a10: rgba(0, 0, 0, 0.08);
  --color-white-a12: rgba(0, 0, 0, 0.09);
  --color-accent: #0a7fd1;
  --color-on-accent: #ffffff;
  --mint-text: #1f8a5b;
  --info-text: #0a6db3;
  --color-warning: #b7791f;
  --warning-text: #9a6700;
  --usage-danger: #c42b2b;
  --color-focus-ring: rgba(10, 127, 209, 0.8);
  --overlay-rgb: 24, 24, 30;
  --island-fill: #f2f2f5;
}
* { box-sizing: border-box; }
html, body { margin: 0; background: transparent; }
body { user-select: none; }
button, input, textarea, select { font: inherit; }
#stage { display: inline-block; padding: 8px; vertical-align: top; }
.fuyu-shot { color: var(--color-text); background: var(--island-fill); }
.fuyu-shot--page { display: flex; flex-direction: column; gap: 14px; padding: 18px 20px 20px; overflow: hidden; border-radius: 32px; box-shadow: inset 0 0 0 1px var(--color-white-a08); }
.fuyu-shot__header { flex: none; min-height: 34px; display: flex; align-items: center; gap: 8px; }
.fuyu-shot__dot { width: 26px; height: 26px; display: grid; place-items: center; color: var(--color-accent); background: color-mix(in srgb, var(--color-accent) 20%, transparent); border-radius: 999px; font-size: 12px; font-weight: 700; line-height: 1; }
.fuyu-shot__content { flex: 1; min-height: 0; contain: layout style; }
.fuyu-shot__content, .fuyu-shot__content * { scrollbar-width: none !important; }
.fuyu-shot__content::-webkit-scrollbar, .fuyu-shot__content *::-webkit-scrollbar { display: none !important; width: 0 !important; height: 0 !important; }
.fuyu-shot__content > .plugin-slot[data-slot="island.page/v1"] { display: block; height: 100%; min-width: 0; overflow-x: hidden; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: none; }
.fuyu-shot--bar { display: inline-flex; align-items: center; gap: 8px; height: 38px; padding: 0 18px; border-radius: 23.5px; white-space: nowrap; }
.fuyu-shot__fit { display: inline-flex; flex: none; align-items: center; width: max-content; }
.fuyu-shot--strip { height: auto; min-height: 38px; padding-block: 6px; }
.fuyu-shot--wings { gap: 0; }
.fuyu-shot__notch { flex: none; width: 112px; }
.fuyu-shot-pair { display: flex; flex-wrap: wrap; align-items: flex-start; gap: 12px; }
.fuyu-shot-settings.settings-stage { height: auto; padding: 24px; border-radius: 14px; }
.fuyu-shot-settings .plugin-dialog { max-width: 100%; max-height: none; animation: none; }
.fuyu-shot--window { display: flex; flex-direction: column; overflow: hidden; border-radius: 12px; box-shadow: inset 0 0 0 1px var(--color-white-a12), 0 8px 24px rgba(0, 0, 0, 0.28); }
.fuyu-shot__titlebar { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 8px; height: 30px; padding: 0 12px; color: var(--text-2); background: var(--color-white-a06); font-size: 12px; }
.fuyu-shot__window { position: relative; min-height: 0; overflow: auto; }
.fuyu-shot__window > .plugin-slot[data-slot="plugin-window.view/v1"] { display: block; height: 100%; }
.plugin-slot {
  display: contents;
  color-scheme: dark;
  --fuyu-plugin-text: var(--text-1);
  --fuyu-plugin-text-secondary: var(--text-2);
  --fuyu-plugin-text-muted: var(--text-3);
  --fuyu-plugin-surface: var(--color-white-a06);
  --fuyu-plugin-surface-hover: var(--color-white-a10);
  --fuyu-plugin-border: var(--color-white-a12);
  --fuyu-plugin-accent: var(--color-accent);
  --fuyu-plugin-on-accent: var(--color-on-accent);
  --fuyu-plugin-success: var(--color-light-working);
  --fuyu-plugin-info: var(--color-accent);
  --fuyu-plugin-warning: var(--color-warning);
  --fuyu-plugin-danger: var(--usage-danger);
  --fuyu-plugin-font: var(--font-ui);
  --fuyu-plugin-radius: var(--radius-md);
  --fuyu-plugin-accent-soft: color-mix(in srgb, var(--color-accent) 16%, transparent);
  --fuyu-plugin-success-soft: color-mix(in srgb, var(--fuyu-plugin-success) 16%, transparent);
  --fuyu-plugin-warning-soft: color-mix(in srgb, var(--fuyu-plugin-warning) 16%, transparent);
  --fuyu-plugin-danger-soft: color-mix(in srgb, var(--fuyu-plugin-danger) 16%, transparent);
  --fuyu-plugin-focus-ring: var(--color-focus-ring);
  --fuyu-plugin-glass: color-mix(in srgb, var(--color-surface-dark) 62%, transparent);
  --fuyu-plugin-glass-blur: blur(18px) saturate(1.4);
  --fuyu-plugin-shadow: 0 8px 24px rgba(var(--overlay-rgb, 0, 0, 0), 0.36);
  --fuyu-plugin-radius-sm: var(--radius-sm);
  --fuyu-plugin-radius-lg: var(--radius-lg);
  --fuyu-plugin-radius-xl: var(--radius-xl);
  --fuyu-plugin-radius-pill: var(--radius-pill);
  --fuyu-plugin-space-xs: var(--space-xs);
  --fuyu-plugin-space-sm: var(--space-sm);
  --fuyu-plugin-space-md: var(--space-md);
  --fuyu-plugin-space-lg: var(--space-lg);
  --fuyu-plugin-space-xl: var(--space-xl);
  --fuyu-plugin-motion-fast: var(--motion-fast);
  --fuyu-plugin-motion-base: var(--motion-base);
  --fuyu-plugin-motion-medium: var(--motion-medium);
  --fuyu-plugin-ease: var(--motion-ease);
  --fuyu-plugin-ease-out: var(--motion-ease-out);
}
.island-light .plugin-slot { color-scheme: light; --fuyu-plugin-success: var(--mint-text); --fuyu-plugin-info: var(--info-text); --fuyu-plugin-warning: var(--warning-text); --fuyu-plugin-accent-soft: color-mix(in srgb, var(--color-accent) 12%, transparent); --fuyu-plugin-success-soft: color-mix(in srgb, var(--fuyu-plugin-success) 12%, transparent); --fuyu-plugin-warning-soft: color-mix(in srgb, var(--fuyu-plugin-warning) 12%, transparent); --fuyu-plugin-danger-soft: color-mix(in srgb, var(--fuyu-plugin-danger) 12%, transparent); --fuyu-plugin-glass: color-mix(in srgb, var(--color-white) 72%, transparent); --fuyu-plugin-shadow: 0 8px 24px rgba(var(--overlay-rgb, 0, 0, 0), 0.14); }
`;

export const escapeScript = (text) => text.replace(/<\/(script)/gi, "<\\/$1");
export const escapeStyle = (text) => text.replace(/<\/(style)/gi, "<\\/$1");

export const FROZEN_CSS = `*, *::before, *::after { animation-duration: 0s !important; animation-delay: 0s !important; transition-duration: 0s !important; transition-delay: 0s !important; }`;

export function shotPage({ js, css, plugin }) {
  return [
    '<!doctype html><html><head><meta charset="utf-8">',
    `<style>${escapeStyle(SHELL_CSS)}${escapeStyle(FROZEN_CSS)}</style>`,
    `<style data-fuyu-plugin=${JSON.stringify(plugin)}>${escapeStyle(css)}</style>`,
    '</head><body><div id="stage" class="stage"></div>',
    `<script>${escapeScript(js)}</script>`,
    "</body></html>\n",
  ].join("");
}

export function coverPage({ image, width, height, color, theme, strip }) {
  const base = theme === "light" ? "#ffffff" : "#141418";
  const share = theme === "light" ? 14 : 22;
  const room = strip ? 0.6 : 0.84;
  const shadow = `drop-shadow(0 ${Math.round(width * 0.012)}px ${Math.round(width * 0.03)}px rgba(0,0,0,${theme === "light" ? 0.18 : 0.36}))`;
  return [
    '<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0}',
    `#cover{width:${width}px;height:${height}px;display:grid;place-items:center;overflow:hidden;background:color-mix(in srgb, ${color} ${share}%, ${base});}`,
    `#cover img{display:block;max-width:${Math.round(width * room)}px;max-height:${Math.round(height * 0.8)}px;filter:${shadow};}`,
    `</style></head><body><div id="cover"><img alt="" src="data:image/png;base64,${image.toString("base64")}"></div></body></html>\n`,
  ].join("");
}
