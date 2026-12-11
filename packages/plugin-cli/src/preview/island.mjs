import { join } from "node:path";
import { sourceFor } from "../entries.mjs";
import { BuildError } from "../errors.mjs";
import { bundleShots, findSample } from "../shots/bundle.mjs";
import { BOARD_SIZES } from "../shots/core.mjs";
import { TRY_PARAMS_MARK, tryPage } from "../shots/try.mjs";
import { escapeHtml } from "./markdown.mjs";

export function boardEntries(root, app, appKey = "fuyu") {
  const source = (window) => (typeof app?.client?.[window] === "string" ? join(root, sourceFor(root, app.client[window], `${appKey}.client.${window}`)) : null);
  return { client: source("island"), settings: source("settings"), pluginWindow: source("plugin-window") };
}

export async function islandPage(root, pkg, app, appKey = "fuyu", appCss = "") {
  if (!["island", "settings", "plugin-window"].some((window) => typeof app?.client?.[window] === "string")) return { html: null, sample: null, warnings: [] };
  const warnings = [];
  let sample = null;
  try {
    sample = findSample(root);
    const bundled = await bundleShots({ dir: root, ...boardEntries(root, app, appKey), sample, plugin: String(pkg.name ?? ""), mode: "preview" });
    warnings.push(...bundled.warnings);
    if (!sample) warnings.push({ code: "preview:sample", message: "no shots/sample.ts: the plugin's interface runs without data, so every host call fails; see screenshots.md" });
    const title = typeof pkg.name === "string" ? pkg.name : "";
    return { html: tryPage({ js: bundled.js, css: bundled.css, plugin: String(pkg.name ?? ""), title, appCss }), sample, warnings };
  } catch (error) {
    if (!(error instanceof BuildError)) throw error;
    const details = (error.issues ?? []).map((issue) => `${issue.file ? `${issue.file}${issue.line ? `:${issue.line}` : ""}: ` : ""}${issue.message}`);
    warnings.push({ code: "preview:island", message: [error.message, ...details].join("; ") });
    return { html: null, sample, warnings };
  }
}

const CSS = `
.fp-island { display: grid; justify-items: start; gap: 12px; padding: 20px 24px 8px; color: rgba(248, 246, 240, 0.72); }
.fp-island__head { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 20px; }
.fp-island__title { margin: 0; color: #f8f6f0; font-size: 13px; font-weight: 600; }
.fp-island__controls { display: flex; flex-wrap: wrap; gap: 6px 16px; }
.fp-island__controls button { padding: 4px 10px; border: 1px solid rgba(255, 255, 255, 0.16); border-radius: 999px; color: inherit; background: transparent; cursor: pointer; font-size: 12px; }
.fp-island__controls button[aria-pressed="true"] { color: #06202c; background: #74d6ff; border-color: #74d6ff; }
.fp-island__group { display: flex; gap: 6px; }
.fp-island__frame { display: block; width: 840px; max-width: 100%; height: 460px; border: 0; border-radius: 14px; background: transparent; }
.fp-island__hint { margin: 0; max-width: 840px; font-size: 12px; line-height: 1.6; }
.fp-island__hint code { font-family: Consolas, "Cascadia Mono", monospace; font-size: 11.5px; }
`;

const SCRIPT = `(() => {
  const html = JSON.parse(document.getElementById("fp-try").textContent);
  const frame = document.querySelector(".fp-island__frame");
  const state = JSON.parse(frame.dataset.start);
  if (frame.dataset.hosted === "true") state.host = location.origin;
  const buttons = [...document.querySelectorAll("[data-try]")];
  const load = () => {
    for (const button of buttons) {
      const [key, value] = button.dataset.try.split("=");
      if (key !== "reload") button.setAttribute("aria-pressed", String(state[key] === value));
    }
    frame.srcdoc = html.replace(${JSON.stringify(TRY_PARAMS_MARK).replace(/</g, "\\u003c")}, "\\u003cscript>window.__fuyuTry = " + JSON.stringify(state).replace(/</g, "\\\\u003c") + ";\\u003c/script>");
  };
  for (const button of buttons) {
    button.addEventListener("click", () => {
      const [key, value] = button.dataset.try.split("=");
      if (key !== "reload") state[key] = value;
      load();
    });
  }
  addEventListener("message", (event) => {
    const size = event.source === frame.contentWindow && event.origin === "null" ? event.data?.fuyuTry : null;
    if (size && Number.isFinite(size.height)) frame.style.height = Math.min(Math.max(size.height, 120), 1600) + "px";
  });
  load();
})();
`;

export function islandSection({ html, theme = "dark", locale = "zh-CN", size = "wide", hosted = false }) {
  if (!html) return "";
  const data = JSON.stringify(html).replace(/</g, "\\u003c");
  const button = (key, value, label) => `<button type="button" data-try="${key}=${value}">${escapeHtml(label)}</button>`;
  const group = (label, buttons) => `<div class="fp-island__group" role="group" aria-label="${label}">${buttons.join("")}</div>`;
  const controls = [
    group("Theme", [button("theme", "dark", "Dark"), button("theme", "light", "Light")]),
    group("Language", [button("locale", "zh-CN", "中文"), button("locale", "en", "English")]),
    group("Width", [button("size", "wide", "Wide"), button("size", "narrow", "Narrow")]),
    button("reload", "", "Restart"),
  ];
  return `<style>${CSS}</style>
<section class="fp-island" data-preview="island">
<div class="fp-island__head">
<h2 class="fp-island__title">${hosted ? "In Fuyu, with the host code running" : "In Fuyu, with sample data"}</h2>
<div class="fp-island__controls">${controls.join("")}</div>
</div>
<iframe class="fp-island__frame" title="Plugin preview" sandbox="allow-scripts"${hosted ? ' data-hosted="true"' : ""} data-start="${escapeHtml(JSON.stringify({ theme, locale, size }))}"></iframe>
<p class="fp-island__hint">The plugin's own collapsed-bar items, alerts, notices and island pages, its plugin windows, and its settings sections as the Settings tab of its details shows them, running in a sandboxed frame. Both parts share one <code>shots/sample.ts</code>: every <code>ctx.host.call</code> and service call is answered by it, its functions can answer clicks and send events, and time starts at its <code>now</code> and runs on. ${hosted ? "The host part runs in a plugin host on this computer with fake services: <code>ctx.host.call</code> reaches its <code>ctx.clients.handle</code> and what it publishes reaches <code>ctx.host.on</code>; the sample answers the services Fuyu would provide." : "The host part does not run, so a click the sample does not answer shows a note instead."} Wide is the default panel (${BOARD_SIZES.wide.page}px) and the details dialog (${BOARD_SIZES.wide.settings}px); narrow is the narrowest panel (${BOARD_SIZES.narrow.page}px) and the dialog in the narrowest settings window (${BOARD_SIZES.narrow.settings}px). Alerts and notices are shown as if active. The shells around the plugin are redrawn, not Fuyu's own; the settings dialog uses Fuyu's styles. <code>fuyu-plugin shots --matrix</code> saves every combination as a PNG.</p>
</section>
<script type="application/json" id="fp-try">${data}</script>
<script>${SCRIPT}</script>`;
}
