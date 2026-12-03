import { join } from "node:path";
import { sourceFor } from "../entries.mjs";
import { BuildError } from "../errors.mjs";
import { bundleShots, findSample } from "../shots/bundle.mjs";
import { TRY_PARAMS_MARK, tryPage } from "../shots/try.mjs";
import { escapeHtml } from "./markdown.mjs";

export async function islandPage(root, pkg, app, appKey = "fuyu") {
  if (typeof app?.client?.island !== "string") return { html: null, sample: null, warnings: [] };
  const warnings = [];
  let sample = null;
  try {
    sample = findSample(root);
    const client = join(root, sourceFor(root, app.client.island, `${appKey}.client.island`));
    const bundled = await bundleShots({ dir: root, client, sample, mode: "try" });
    warnings.push(...bundled.warnings);
    if (!sample) warnings.push({ code: "preview:sample", message: "no shots/sample.ts: the island page runs without data, so every host call fails; see screenshots.md" });
    const title = typeof pkg.name === "string" ? pkg.name : "";
    return { html: tryPage({ js: bundled.js, css: bundled.css, plugin: String(pkg.name ?? ""), title }), sample, warnings };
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
.fp-island__controls { display: flex; flex-wrap: wrap; gap: 6px; }
.fp-island__controls button { padding: 4px 10px; border: 1px solid rgba(255, 255, 255, 0.16); border-radius: 999px; color: inherit; background: transparent; cursor: pointer; font-size: 12px; }
.fp-island__controls button[aria-pressed="true"] { color: #06202c; background: #74d6ff; border-color: #74d6ff; }
.fp-island__frame { display: block; width: 840px; max-width: 100%; height: 460px; border: 0; border-radius: 14px; background: transparent; }
.fp-island__hint { margin: 0; max-width: 840px; font-size: 12px; line-height: 1.6; }
.fp-island__hint code { font-family: Consolas, "Cascadia Mono", monospace; font-size: 11.5px; }
`;

const SCRIPT = `(() => {
  const html = JSON.parse(document.getElementById("fp-try").textContent);
  const frame = document.querySelector(".fp-island__frame");
  const state = JSON.parse(frame.dataset.start);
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

export function islandSection({ html, theme = "dark", locale = "zh-CN" }) {
  if (!html) return "";
  const data = JSON.stringify(html).replace(/</g, "\\u003c");
  const button = (key, value, label) => `<button type="button" data-try="${key}=${value}">${escapeHtml(label)}</button>`;
  return `<style>${CSS}</style>
<section class="fp-island" data-preview="island">
<div class="fp-island__head">
<h2 class="fp-island__title">On the island, with sample data</h2>
<div class="fp-island__controls">${button("theme", "dark", "Dark")}${button("theme", "light", "Light")}${button("locale", "zh-CN", "中文")}${button("locale", "en", "English")}${button("reload", "", "Restart")}</div>
</div>
<iframe class="fp-island__frame" title="Island preview" sandbox="allow-scripts" data-start="${escapeHtml(JSON.stringify({ theme, locale }))}"></iframe>
<p class="fp-island__hint">The plugin's own island page and collapsed-bar item, running in a sandboxed frame. Every <code>ctx.host.call</code> and service call is answered by <code>shots/sample.ts</code>, whose functions can answer clicks and send events; time starts at its <code>now</code> and runs on. The host part does not run, so a click the sample does not answer shows a note instead. The shell around the plugin is redrawn, not Fuyu's own.</p>
</section>
<script type="application/json" id="fp-try">${data}</script>
<script>${SCRIPT}</script>`;
}
