import { auditTheme, MIN_CONTRAST, SKIPPED_PAGES, pageName } from "../regression-contrast.mjs";

export const MATRIX_DPRS = [1, 1.25, 1.5, 1.75];

export const MATRIX_WIDTHS = [
  { name: "default", width: 1280, height: 900 },
  { name: "narrow", width: 340, height: 900 },
];

export const MATRIX_THEMES = ["dark", "light"];

export const MATRIX_PAGES = [
  "island/collapsed-slots.html?test=1",
  "island/collapsed-message-animation.html?test=1",
  "island/liquid-glass.html?test=1",
  "todo/todo-island.html",
  "messages/message-panel.html?test=1",
  "agent/agent-sessions.html?test=1",
  "music/music-lyrics.html",
  "timer/timer.html",
  "calendar/calendar.html",
  "agent/ask-panel.html",
  "tools/search-panel.html",
  "actions/actions-island.html",
  "settings/settings.html?matrix=1&page=general",
  "settings/settings.html?matrix=1&page=appearance",
  "settings/settings.html?matrix=1&page=theme",
  "settings/settings.html?matrix=1&page=aiServices",
  "settings/settings.html?matrix=1&page=shortcuts",
  "clipboard/clipboard-popup.html?test=1",
  "clipboard/clipboard-preview.html?test=1",
  "settings/i18n.html?test=1&translation=1",
];

const NARROW_CLAMP_ID = "fuyu-matrix-narrow-clamp";
const OVERFLOW_TOLERANCE_PX = 2;

export function parseCsvDprs(raw) {
  const parts = String(raw ?? "").split(",").map((v) => v.trim()).filter(Boolean);
  if (parts.length === 0) return null;
  const dprs = parts.map(Number);
  if (dprs.some((n) => !Number.isFinite(n) || n <= 0 || n > 4)) return null;
  return dprs;
}

export function parseCsvWidths(raw) {
  const parts = String(raw ?? "").split(",").map((v) => v.trim()).filter(Boolean);
  if (parts.length === 0) return null;
  const widths = [];
  for (const part of parts) {
    const preset = MATRIX_WIDTHS.find((w) => w.name === part);
    if (preset) {
      widths.push(preset);
      continue;
    }
    const px = Number(part);
    if (!Number.isInteger(px) || px < 200 || px > 3840) return null;
    widths.push({ name: `${px}px`, width: px, height: 900 });
  }
  return widths;
}

export function parseCsvThemes(raw) {
  const parts = String(raw ?? "").split(",").map((v) => v.trim()).filter(Boolean);
  if (parts.length === 0) return null;
  if (parts.some((p) => !MATRIX_THEMES.includes(p))) return null;
  return parts;
}

export function parseMatrixFlag(args) {
  let enabled = false;
  let dprs = MATRIX_DPRS;
  let widths = MATRIX_WIDTHS;
  let themes = MATRIX_THEMES;
  const rest = [];
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === "--matrix") {
      enabled = true;
    } else if (arg === "--dpr") {
      enabled = true;
      dprs = parseCsvDprs(args[++i]);
      if (!dprs) return { error: "--dpr takes comma-separated numbers in (0, 4], e.g. --dpr 1,1.25,1.5,1.75." };
    } else if (arg === "--width") {
      enabled = true;
      widths = parseCsvWidths(args[++i]);
      if (!widths) return { error: "--width takes default, narrow, or pixel widths in [200, 3840], e.g. --width default,narrow." };
    } else if (arg === "--theme") {
      enabled = true;
      themes = parseCsvThemes(args[++i]);
      if (!themes) return { error: "--theme takes comma-separated dark/light values, e.g. --theme dark,light." };
    } else {
      rest.push(arg);
    }
  }
  return { matrix: enabled ? { dprs, widths, themes } : null, rest };
}

export function matrixVariants({ dprs = MATRIX_DPRS, widths = MATRIX_WIDTHS, themes = MATRIX_THEMES } = {}) {
  const variants = [];
  for (const widthSpec of widths) {
    for (const dpr of dprs) {
      for (const theme of themes) {
        variants.push({
          ...widthSpec,
          dpr,
          theme,
          label: `${widthSpec.name}@${dpr}x/${theme}`,
        });
      }
    }
  }
  return variants;
}

export function selectMatrixPages(words, allPages) {
  if (!words || words.length === 0) return [...MATRIX_PAGES];
  const chosen = [];
  const add = (page) => {
    if (!chosen.includes(page)) chosen.push(page);
  };
  for (const word of words) {
    const fromMatrix = MATRIX_PAGES.filter((page) => page.includes(word));
    if (fromMatrix.length > 0) {
      for (const page of fromMatrix) add(page);
    } else {
      for (const page of allPages.filter((candidate) => candidate.includes(word))) add(page);
    }
  }
  return chosen;
}

export function buildNarrowClampScript(viewportWidth) {
  const isNarrow = viewportWidth <= 360;
  return `(async () => {
  const prev = document.getElementById("${NARROW_CLAMP_ID}");
  if (${!isNarrow}) {
    prev?.remove();
    window.dispatchEvent(new Event("resize"));
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    return;
  }
  const fixtureRules = [];
  const collect = (rules) => {
    for (const rule of rules) {
      if (rule.cssRules && !rule.selectorText) collect(rule.cssRules);
      else if (rule.selectorText) fixtureRules.push(rule);
    }
  };
  for (const sheet of document.styleSheets) {
    const node = sheet.ownerNode;
    if (node && node.tagName === "STYLE" && !node.hasAttribute("data-vite-dev-id") && node.id !== "fuyu-contrast-light" && node.id !== "fuyu-contrast-freeze" && node.id !== "${NARROW_CLAMP_ID}") {
      try { collect(sheet.cssRules); } catch {}
    }
  }
  const clampSelectors = [];
  for (const rule of fixtureRules) {
    const w = rule.style.width;
    const minW = rule.style.minWidth;
    const wPx = w && w.endsWith("px") ? parseFloat(w) : 0;
    const minPx = minW && minW.endsWith("px") ? parseFloat(minW) : 0;
    if (wPx > ${viewportWidth} || minPx > ${viewportWidth} || w === "max-content") {
      clampSelectors.push(rule.selectorText);
    }
  }
  const css = [
    "html, body { max-width: 100vw !important; overflow-x: hidden !important; }",
    "#pages, #frames, main { padding-left: 0 !important; padding-right: 0 !important; max-width: 100vw !important; }",
    ...clampSelectors.map((s) => ":is(" + s + ") { width: 100% !important; min-width: 0 !important; max-width: 100vw !important; box-sizing: border-box !important; }"),
  ].join("\\n");
  const style = prev ?? document.createElement("style");
  style.id = "${NARROW_CLAMP_ID}";
  style.textContent = css;
  if (!prev) document.head.appendChild(style);
  window.dispatchEvent(new Event("resize"));
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
})()`;
}

export const OVERFLOW_AUDIT = `(() => {
  const TOL = ${OVERFLOW_TOLERANCE_PX};
  const fixtureSelectors = [];
  const collect = (rules) => {
    for (const rule of rules) {
      if (rule.cssRules && !rule.selectorText) collect(rule.cssRules);
      else if (rule.selectorText) fixtureSelectors.push(rule.selectorText);
    }
  };
  for (const sheet of document.styleSheets) {
    const node = sheet.ownerNode;
    if (node && node.tagName === "STYLE" && !node.hasAttribute("data-vite-dev-id") && node.id !== "fuyu-contrast-light" && node.id !== "fuyu-contrast-freeze" && node.id !== "${NARROW_CLAMP_ID}") {
      try { collect(sheet.cssRules); } catch {}
    }
  }
  const isFixtureWrapper = (el) => {
    if (el === document.body || el === document.documentElement) return true;
    const id = el.id;
    if (id === "root" || id === "pages" || id === "frames" || id === "fixture" || id === "results" || id === "rings") return true;
    if (el.classList.contains("caption") || el.classList.contains("stage") || el.classList.contains("frame")) return true;
    return fixtureSelectors.some((sel) => {
      if (sel.includes(" ") || sel.includes(">")) return false;
      try { return el.matches(sel); } catch { return false; }
    });
  };
  const isHidden = (el) => {
    if (el.closest("pre, #results, script, style, svg, canvas, [aria-hidden='true'], [hidden]")) return true;
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility !== "visible") return true;
    const rect = el.getBoundingClientRect();
    if (rect.width < 2 || rect.height < 2) return true;
    let opacity = 1;
    for (let n = el; n && n.nodeType === 1; n = n.parentElement) {
      opacity *= Number(getComputedStyle(n).opacity);
      if (opacity < 0.1) return true;
    }
    return false;
  };
  const hasScrollableX = (el) => {
    const ox = getComputedStyle(el).overflowX;
    return ox === "auto" || ox === "scroll";
  };
  const insideScrollableX = (el) => {
    for (let n = el.parentElement; n && n !== document.body; n = n.parentElement) {
      if (hasScrollableX(n)) return true;
    }
    return false;
  };
  const isIntentionalEllipsis = (el, cs) => {
    if (cs.textOverflow !== "ellipsis") return false;
    if (cs.overflowX !== "hidden" && cs.overflowX !== "clip") return false;
    return el.clientWidth >= 16;
  };
  const hasVisibleOverflow = (el) => {
    const hostRect = el.getBoundingClientRect();
    for (const child of el.querySelectorAll("*")) {
      if (isHidden(child)) continue;
      const r = child.getBoundingClientRect();
      if (r.right > hostRect.right + TOL || r.left < hostRect.left - TOL) return true;
    }
    return [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim().length > 0);
  };
  const overflowing = new Set();
  const candidates = [...document.body.querySelectorAll("*")];
  for (const el of candidates) {
    if (isFixtureWrapper(el) || isHidden(el)) continue;
    if (hasScrollableX(el) || insideScrollableX(el)) continue;
    const cs = getComputedStyle(el);
    if (isIntentionalEllipsis(el, cs)) continue;
    const delta = el.scrollWidth - el.clientWidth;
    if (delta > TOL && el.clientWidth > 0 && hasVisibleOverflow(el)) overflowing.add(el);
  }
  const found = new Map();
  for (const el of overflowing) {
    let hasOverflowingChild = false;
    for (const other of overflowing) {
      if (other !== el && el.contains(other)) {
        hasOverflowingChild = true;
        break;
      }
    }
    if (hasOverflowingChild) continue;
    const overflowPx = Math.round(el.scrollWidth - el.clientWidth);
    const cls = (el.getAttribute("class") || "").split(/\\s+/).filter(Boolean)[0];
    const key = el.tagName.toLowerCase() + (cls ? "." + cls : "");
    const prev = found.get(key);
    if (prev && prev.overflowPx >= overflowPx) continue;
    found.set(key, {
      key,
      overflowPx,
      clientWidth: Math.round(el.clientWidth),
      scrollWidth: Math.round(el.scrollWidth),
      text: (el.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 36),
    });
  }
  return JSON.stringify([...found.values()].sort((a, b) => b.overflowPx - a.overflowPx));
})()`;

export async function auditOverflow(session) {
  const { result } = await session.send("Runtime.evaluate", { expression: OVERFLOW_AUDIT, returnByValue: true });
  try { return JSON.parse(result?.value ?? "[]"); } catch { return []; }
}

export async function checkPageMatrix({ session, base, page, contrastAllowlist, matrix, runPage, passedChecks }) {
  const lines = [];
  const log = (line) => lines.push(line);
  const started = Date.now();
  const { outcome, state, errors } = await runPage(session, base + page);
  if (outcome !== "passed") {
    const seconds = ((Date.now() - started) / 1000).toFixed(1);
    log(`✗ ${page}  ${outcome}, ${passedChecks(state.text ?? "")} checks, ${seconds}s`);
    const shown = (state.text ?? "").split("\n").filter((line) => line.trim());
    for (const line of shown.filter((line) => !line.startsWith("PASS ")).slice(-5)) log(`    ${line}`);
    for (const error of errors.slice(0, 3)) log(`    ${error.split("\n")[0]}`);
    return { passed: false, lines, cells: 0, failures: 1 };
  }
  const variants = matrixVariants(matrix);
  const failures = [];
  let lastWidth = null;
  let lastDpr = null;
  try {
    for (const cell of variants) {
      if (cell.width !== lastWidth || cell.dpr !== lastDpr) {
        await session.send("Emulation.setDeviceMetricsOverride", {
          width: cell.width,
          height: cell.height,
          deviceScaleFactor: cell.dpr,
          mobile: false,
        });
        await session.send("Runtime.evaluate", {
          expression: buildNarrowClampScript(cell.width),
          awaitPromise: true,
          returnByValue: true,
        });
        lastWidth = cell.width;
        lastDpr = cell.dpr;
      }
      const contrast = SKIPPED_PAGES.includes(pageName(page))
        ? []
        : await auditTheme(session, page, contrastAllowlist, cell.theme, { settleMs: 60 });
      const overflow = await auditOverflow(session);
      if (contrast.length > 0 || overflow.length > 0) {
        failures.push({ cell: cell.label, contrast, overflow });
      }
    }
  } finally {
    await session.send("Emulation.clearDeviceMetricsOverride").catch(() => {});
  }
  const seconds = ((Date.now() - started) / 1000).toFixed(1);
  const passed = failures.length === 0;
  log(`${passed ? "✓" : "✗"} ${page}  matrix ${variants.length - failures.length}/${variants.length} cells, ${seconds}s`);
  for (const failure of failures) {
    if (failure.overflow.length > 0) {
      log(`    [${failure.cell}] overflow: ${failure.overflow.length} element(s)`);
      for (const item of failure.overflow.slice(0, 6)) {
        log(`      +${item.overflowPx}px (${item.scrollWidth}/${item.clientWidth}) ${item.key} "${item.text}"`);
      }
    }
    if (failure.contrast.length > 0) {
      log(`    [${failure.cell}] contrast: ${failure.contrast.length} text(s) under ${MIN_CONTRAST}:1`);
      for (const item of failure.contrast.slice(0, 6)) {
        log(`      ${item.ratio} ${item.key} "${item.text}" ${item.color} on ${item.background}`);
      }
    }
  }
  return { passed, lines, cells: variants.length, failures: failures.length };
}
