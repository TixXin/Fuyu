import { VIEW_SURFACES, resolveViewText } from "@fuyu/plugin-view";
import { escapeHtml, markdownHtml } from "../preview/markdown.mjs";

const SURFACE_META = {
  "command-palette": { label: "Command Palette", zh: "快速面板", width: 640 },
  tray: { label: "Tray Card", zh: "托盘卡片", width: 320 },
  mobile: { label: "Mobile Card", zh: "手机卡片", width: 360 },
  "island-gpui": { label: "GPUI Island", zh: "GPUI 原生岛", width: 520 },
  "desktop-card": { label: "Desktop Card", zh: "桌面卡片", width: 340 },
  "macos-widget": { label: "macOS Widget", zh: "macOS 小组件", width: 340 },
};

const CSS = `
.fp-views { display: grid; gap: 14px; padding: 20px 24px 12px; color: rgba(248, 246, 240, 0.82); border-bottom: 1px solid rgba(255, 255, 255, 0.08); }
.fp-views__head { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 18px; }
.fp-views__title { margin: 0; color: #f8f6f0; font-size: 13.5px; font-weight: 600; }
.fp-views__bar { display: flex; flex-wrap: wrap; gap: 6px; }
.fp-views__bar button { padding: 4px 11px; border: 1px solid rgba(255, 255, 255, 0.16); border-radius: 999px; color: inherit; background: transparent; cursor: pointer; font-size: 12px; }
.fp-views__bar button[aria-pressed="true"] { color: #06202c; background: #74d6ff; border-color: #74d6ff; font-weight: 600; }
.fp-views__grid { display: grid; grid-template-columns: minmax(280px, max-content) minmax(260px, 1fr); gap: 16px; align-items: start; }
.fp-views__canvas { padding: 14px; border-radius: 16px; border: 1px solid rgba(255, 255, 255, 0.12); background: rgba(22, 24, 29, 0.92); }
.fp-views__canvas--light { background: #f5f7fa; color: #16181d; border-color: rgba(15, 23, 42, 0.12); }
.fp-views__doc-head { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; margin-bottom: 10px; }
.fp-views__doc-title { margin: 0; font-size: 13px; font-weight: 600; }
.fp-views__badge { display: inline-block; padding: 2px 7px; border-radius: 999px; font-size: 11px; background: rgba(116, 214, 255, 0.14); color: #74d6ff; }
.fp-views__badge--warn { background: rgba(251, 191, 36, 0.16); color: #fbbf24; }
.fp-views__badge--ok { background: rgba(52, 211, 153, 0.16); color: #34d399; }
.fp-views__metric { display: grid; gap: 4px; padding: 10px 12px; border-radius: 12px; background: rgba(255, 255, 255, 0.04); }
.fp-views__metric-val { font-size: 24px; font-weight: 700; line-height: 1.2; }
.fp-views__metric-label { font-size: 12.5px; opacity: 0.82; }
.fp-views__metric-cap { font-size: 11.5px; opacity: 0.65; }
.fp-views__list { display: grid; gap: 6px; }
.fp-views__sec { font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; opacity: 0.6; margin-top: 6px; }
.fp-views__row { display: flex; justify-content: space-between; align-items: center; gap: 8px; padding: 7px 10px; border-radius: 10px; background: rgba(255, 255, 255, 0.04); }
.fp-views__row-sub { font-size: 11.5px; opacity: 0.66; }
.fp-views__pills { display: flex; flex-wrap: wrap; gap: 5px; margin-top: 6px; }
.fp-views__pill { padding: 3px 9px; border-radius: 8px; font-size: 11.5px; background: rgba(255, 255, 255, 0.08); }
.fp-views__grid-cells { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
.fp-views__cell { padding: 10px; border-radius: 10px; background: rgba(255, 255, 255, 0.05); text-align: center; font-size: 12px; }
.fp-views__form { display: grid; gap: 8px; }
.fp-views__field { display: grid; gap: 3px; font-size: 12px; }
.fp-views__input { padding: 5px 8px; border-radius: 8px; border: 1px solid rgba(255, 255, 255, 0.15); background: rgba(0, 0, 0, 0.18); color: inherit; font-size: 12px; }
.fp-views__controls { display: grid; gap: 6px; }
.fp-views__stack { display: flex; gap: 10px; }
.fp-views__stack--vertical { flex-direction: column; }
.fp-views__stack--horizontal { flex-direction: row; flex-wrap: wrap; }
.fp-views__panel { padding: 12px 14px; border-radius: 12px; border: 1px solid rgba(255, 255, 255, 0.1); background: rgba(255, 255, 255, 0.03); font-size: 12px; line-height: 1.55; }
.fp-views__panel h3 { margin: 0 0 8px; font-size: 12.5px; color: #f8f6f0; }
.fp-views__panel ul { margin: 6px 0 0; padding-left: 16px; }
.fp-views__panel code { font-family: Consolas, "Cascadia Mono", monospace; font-size: 11px; }
`;

function renderActions(actions, locale) {
  if (!Array.isArray(actions) || actions.length === 0) return "";
  return `<div class="fp-views__pills">${actions.map((a) => `<span class="fp-views__pill" data-action-kind="${escapeHtml(a.dispatch?.kind ?? "")}">${escapeHtml(resolveViewText(a.title, locale, a.id))}</span>`).join("")}</div>`;
}

function renderBlockHtml(block, locale) {
  if (!block || typeof block !== "object") return "";
  if (block.type === "metric") {
    const val = resolveViewText(block.value, locale);
    const label = resolveViewText(block.label, locale);
    const cap = resolveViewText(block.caption, locale);
    const trend = block.trend ? `<span class="fp-views__badge">${escapeHtml(`${block.trend.direction} ${resolveViewText(block.trend.label, locale)}`.trim())}</span>` : "";
    return `<div class="fp-views__metric" data-block="metric" data-tone="${escapeHtml(block.tone ?? "neutral")}"><div class="fp-views__metric-val">${escapeHtml(val)} ${trend}</div><div class="fp-views__metric-label">${escapeHtml(label)}</div>${cap ? `<div class="fp-views__metric-cap">${escapeHtml(cap)}</div>` : ""}${renderActions(block.actions, locale)}</div>`;
  }
  if (block.type === "list") {
    const search = block.searchBar ? `<input class="fp-views__input" disabled placeholder="${escapeHtml(resolveViewText(block.searchBar.placeholder, locale, "Search..."))}">` : "";
    const renderItems = (items) =>
      (items ?? [])
        .map((item) => {
          const sub = resolveViewText(item.subtitle, locale);
          const accs = (item.accessories ?? []).map((a) => resolveViewText(a.text, locale)).filter(Boolean).join(" · ");
          return `<div class="fp-views__row"><div><div>${escapeHtml(resolveViewText(item.title, locale, item.id))}</div>${sub ? `<div class="fp-views__row-sub">${escapeHtml(sub)}</div>` : ""}</div><div>${accs ? `<span class="fp-views__row-sub">${escapeHtml(accs)}</span>` : ""}${renderActions(item.actions, locale)}</div></div>`;
        })
        .join("");
    const body = Array.isArray(block.sections)
      ? block.sections.map((sec) => `${sec.title ? `<div class="fp-views__sec">${escapeHtml(resolveViewText(sec.title, locale))}</div>` : ""}${renderItems(sec.items)}`).join("")
      : renderItems(block.items);
    return `<div class="fp-views__list" data-block="list">${search}${body}${renderActions(block.actions, locale)}</div>`;
  }
  if (block.type === "grid") {
    const items = Array.isArray(block.sections) ? block.sections.flatMap((s) => s.items ?? []) : block.items ?? [];
    const cells = items
      .map((item) => {
        const swatch = item.content?.color ? `<div style="height:28px;border-radius:6px;margin-bottom:4px;background:${escapeHtml(item.content.color)}"></div>` : "";
        return `<div class="fp-views__cell">${swatch}<div>${escapeHtml(resolveViewText(item.title, locale, item.id))}</div></div>`;
      })
      .join("");
    return `<div class="fp-views__grid-cells" data-block="grid">${cells}</div>`;
  }
  if (block.type === "detail") {
    const meta = (block.metadata ?? [])
      .map((m) => (m.separator ? "<hr>" : `<div><strong>${escapeHtml(resolveViewText(m.label, locale))}:</strong> ${escapeHtml(resolveViewText(m.text ?? m.link?.text ?? m.link?.url, locale))}</div>`))
      .join("");
    return `<div data-block="detail"><div class="markdown">${markdownHtml(block.markdown ?? "")}</div>${meta ? `<div class="fp-views__panel">${meta}</div>` : ""}${renderActions(block.actions, locale)}</div>`;
  }
  if (block.type === "form") {
    const fields = (block.fields ?? [])
      .map((f) => `<label class="fp-views__field"><span>${escapeHtml(resolveViewText(f.title, locale, f.id))} (${escapeHtml(f.type)})</span><input class="fp-views__input" disabled placeholder="${escapeHtml(resolveViewText(f.placeholder, locale))}"></label>`)
      .join("");
    return `<div class="fp-views__form" data-block="form">${fields}<span class="fp-views__pill">${escapeHtml(resolveViewText(block.submitLabel, locale, "Submit"))}</span></div>`;
  }
  if (block.type === "controls") {
    const items = (block.items ?? [])
      .map((c) => {
        const label = resolveViewText(c.label, locale, c.id);
        const state = c.kind === "toggle" ? (c.value ? "ON" : "OFF") : c.kind === "slider" ? `${c.value} [${c.min}..${c.max}]` : "Button";
        return `<div class="fp-views__row"><span>${escapeHtml(label)}</span><span class="fp-views__badge">${escapeHtml(`${c.kind}: ${state}`)}</span></div>`;
      })
      .join("");
    return `<div class="fp-views__controls" data-block="controls">${items}</div>`;
  }
  if (block.type === "stack") {
    const dir = block.direction === "horizontal" ? "horizontal" : "vertical";
    return `<div class="fp-views__stack fp-views__stack--${dir}" data-block="stack">${(block.children ?? []).map((child) => renderBlockHtml(child, locale)).join("")}</div>`;
  }
  return "";
}

function renderSurfacePanel(adapted, locale, theme) {
  const meta = SURFACE_META[adapted.surface] ?? { label: adapted.surface, zh: adapted.surface, width: 480 };
  const docTitle = resolveViewText(adapted.view.title, locale, adapted.view.id ?? "View");
  const statusBadge = adapted.downgraded
    ? `<span class="fp-views__badge fp-views__badge--warn">Downgraded (${adapted.warnings.length})</span>`
    : `<span class="fp-views__badge fp-views__badge--ok">Lossless</span>`;
  const safety = adapted.view.safetyLevel ? `<span class="fp-views__badge">safety: ${escapeHtml(adapted.view.safetyLevel)}</span>` : "";
  const cap = adapted.capabilities;
  const warningsHtml =
    adapted.warnings.length > 0
      ? `<ul>${adapted.warnings.map((w) => `<li data-warning-code="${escapeHtml(w.code)}"><code>${escapeHtml(w.code)}</code> (<code>${escapeHtml(w.path)}</code>): ${escapeHtml(w.message)}</li>`).join("")}</ul>`
      : `<p>No downgrades or omissions on <code>${escapeHtml(adapted.surface)}</code>.</p>`;
  const canvasClass = theme === "light" ? "fp-views__canvas fp-views__canvas--light" : "fp-views__canvas";
  return `<div class="fp-views__grid" data-active-surface="${escapeHtml(adapted.surface)}">
<div class="${canvasClass}" style="width:min(${meta.width}px,100%)">
<div class="fp-views__doc-head"><h3 class="fp-views__doc-title">${escapeHtml(docTitle)}</h3><div>${safety} ${statusBadge}</div></div>
${renderBlockHtml(adapted.view.block, locale)}
</div>
<aside class="fp-views__panel">
<h3>${escapeHtml(meta.label)} · ${escapeHtml(meta.zh)} (<code>${escapeHtml(adapted.surface)}</code>)</h3>
<div>Blocks: <code>${escapeHtml(cap.blocks.join(", "))}</code> · List ≤ ${cap.maxListItems} · Controls: <code>${escapeHtml(cap.controlKinds.join(", "))}</code> ≤ ${cap.maxControls}</div>
${warningsHtml}
</aside>
</div>`;
}

const SCRIPT = `(() => {
  const root = document.querySelector('[data-preview="views"]');
  if (!root) return;
  const data = JSON.parse(document.getElementById("fp-views-data").textContent);
  let activeView = 0;
  let activeSurface = root.dataset.surface || "command-palette";
  const host = root.querySelector(".fp-views__body");
  const surfaceBtns = [...root.querySelectorAll("[data-view-surface]")];
  const viewBtns = [...root.querySelectorAll("[data-view-index]")];
  const draw = () => {
    root.dataset.surface = activeSurface;
    for (const btn of surfaceBtns) btn.setAttribute("aria-pressed", String(btn.dataset.viewSurface === activeSurface));
    for (const btn of viewBtns) btn.setAttribute("aria-pressed", String(Number(btn.dataset.viewIndex) === activeView));
    const entry = data[activeView];
    if (entry && entry.panels[activeSurface]) host.innerHTML = entry.panels[activeSurface];
  };
  for (const btn of surfaceBtns) btn.addEventListener("click", () => { activeSurface = btn.dataset.viewSurface; draw(); });
  for (const btn of viewBtns) btn.addEventListener("click", () => { activeView = Number(btn.dataset.viewIndex); draw(); });
})();`;

export function viewsSection({ views, surface = "command-palette", locale = "zh-CN", theme = "dark" }) {
  if (!Array.isArray(views) || views.length === 0) return "";
  const activeSurface = VIEW_SURFACES.includes(surface) ? surface : "command-palette";
  const rendered = views.map((entry) => ({
    id: entry.id,
    panels: Object.fromEntries(VIEW_SURFACES.map((id) => [id, renderSurfacePanel(entry.surfaces[id], locale, theme)])),
  }));
  const surfaceButtons = VIEW_SURFACES.map(
    (id) => `<button type="button" data-view-surface="${id}" aria-pressed="${id === activeSurface}">${escapeHtml(SURFACE_META[id].label)}</button>`,
  ).join("");
  const viewButtons =
    views.length > 1
      ? `<div class="fp-views__bar" role="group" aria-label="Views">${views.map((v, i) => `<button type="button" data-view-index="${i}" aria-pressed="${i === 0}">${escapeHtml(v.id)}</button>`).join("")}</div>`
      : "";
  const payload = JSON.stringify(rendered).replace(/</g, "\\u003c");
  return `<style>${CSS}</style>
<section class="fp-views" data-preview="views" data-surface="${escapeHtml(activeSurface)}">
<div class="fp-views__head">
<h2 class="fp-views__title">Declarative views (fuyu-view/v1)</h2>
<div class="fp-views__bar" role="group" aria-label="Target surface">${surfaceButtons}</div>
${viewButtons}
</div>
<div class="fp-views__body">${rendered[0].panels[activeSurface]}</div>
</section>
<script type="application/json" id="fp-views-data">${payload}</script>
<script>${SCRIPT}</script>`;
}
