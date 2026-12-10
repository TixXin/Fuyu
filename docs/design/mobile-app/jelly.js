const JELLY_STYLES = ["vector", "flat", "sticker", "mono", "neon", "chunky", "fine"];
const JELLY_FILL = { idle: "#f6e3d3", sleep: "#f6e3d3", running: "#6db6f4", compacting: "#6db6f4", waiting: "#ffcd3c", failed: "#f2554c", done: "#5ed69e", stale: "#a9adb8" };
const JELLY_FILL_LIGHT = { idle: "#ecdcc8", sleep: "#ecdcc8", stale: "#8f93a0" };
const JELLY_BELL = "M5 30.5C5 16 17 7 32 7S59 16 59 30.5c0 3-2.4 5.5-5.4 5.5H10.4C7.4 36 5 33.5 5 30.5Z";
const JELLY_LOBES = [18, 27.3, 36.7, 46];
let jellySeq = 0;

function jelly(mood = "idle", height = 22, cls = "") {
  return `<span class="fj ${cls}" data-mood="${mood}" style="height:${height}px;width:${(height * 58) / 43}px"></span>`;
}

function jellyFillOf(mood, light) {
  return (light && JELLY_FILL_LIGHT[mood]) || JELLY_FILL[mood] || JELLY_FILL.idle;
}

function jellyFace(mood) {
  const eyes = '<ellipse class="e" cx="24" cy="25" rx="2.9" ry="4.1"/><ellipse class="e" cx="40" cy="25" rx="2.9" ry="4.1"/>';
  if (mood === "sleep") return '<path class="l" d="M20.6 25.2a3.4 3.4 0 0 0 6.8 0M36.6 25.2a3.4 3.4 0 0 0 6.8 0"/>';
  if (mood === "done") return '<path class="l" d="M20.6 26.4a3.4 3.4 0 0 1 6.8 0M36.6 26.4a3.4 3.4 0 0 1 6.8 0"/>';
  if (mood === "stale") return '<circle class="e" cx="24" cy="26" r="2.3"/><circle class="e" cx="40" cy="26" r="2.3"/><path class="l" d="M28.6 32.2h6.8"/>';
  if (mood === "running") return `<g transform="translate(-2.2 .6)">${eyes}</g><path class="l" d="M27.4 31.8h4"/>`;
  if (mood === "waiting") return `<g transform="translate(0 -1)">${eyes}</g><path class="e" d="M28.2 30.4h7.6a3.8 3.8 0 0 1-7.6 0Z"/><ellipse fill="#ff6b7a" cx="32" cy="33.1" rx="2" ry="1.1"/>`;
  if (mood === "failed") return `${eyes}<path class="l" d="M18.5 17.2l8 3.2M45.5 17.2l-8 3.2"/>`;
  return eyes;
}

function jellyEffect(mood) {
  const star = (cx, cy, r) => `M${cx} ${cy - r}Q${cx} ${cy} ${cx + r} ${cy}Q${cx} ${cy} ${cx} ${cy + r}Q${cx} ${cy} ${cx - r} ${cy}Q${cx} ${cy} ${cx} ${cy - r}Z`;
  if (mood === "waiting") return '<path fill="none" stroke="#f5b800" stroke-width="3.4" stroke-linecap="round" d="M55 6l1.4-5M59 9.5l4.2-3.4M61 15l5-1"/>';
  if (mood === "done") return `<path fill="#ffd23f" d="${star(57, 4, 4.4)}"/><path fill="#ffd23f" d="${star(62.5, 12, 2.8)}"/>`;
  if (mood === "failed") return '<path fill="none" stroke="#e5352b" stroke-width="3" stroke-linecap="round" d="M55.5 3.5c1.6 0 2.5-.9 2.5-2.5M62.5 3.5c-1.6 0-2.5-.9-2.5-2.5M55.5 7.5c1.6 0 2.5.9 2.5 2.5M62.5 7.5c-1.6 0-2.5.9-2.5 2.5"/>';
  return "";
}

function jellySvg(mood, light) {
  const id = `fjs${(jellySeq += 1)}`;
  const fill = jellyFillOf(mood, light);
  const pale = light && (mood === "idle" || mood === "sleep");
  const outline = pale ? ' stroke="#b49d82" stroke-width="2.4"' : "";
  const lobes = JELLY_LOBES.map((x) => `<circle cx="${x}" cy="39" r="6.6"/>`).join("");
  const shade = `<defs><linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="0" y1="6" x2="0" y2="48"><stop offset="0" stop-color="#fff" stop-opacity=".5"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".14"/></linearGradient></defs>`;
  return `<svg viewBox="3 4 58 43" style="overflow:visible">${shade}<g class="fj-body"><g fill="none"${outline}>${lobes}<path d="${JELLY_BELL}"/></g><g fill="${fill}">${lobes}<path d="${JELLY_BELL}"/></g><g fill="url(#${id})">${lobes}<path d="${JELLY_BELL}"/></g><ellipse fill="#fff" opacity=".6" cx="19" cy="14" rx="7.5" ry="3.4" transform="rotate(-26 19 14)"/><ellipse fill="#ff8fa0" opacity=".72" cx="17.6" cy="31.5" rx="3.6" ry="2.2"/><ellipse fill="#ff8fa0" opacity=".72" cx="46.4" cy="31.5" rx="3.6" ry="2.2"/><g class="fj-face">${jellyFace(mood)}</g></g>${jellyEffect(mood)}</svg>`;
}

function hexRgb(hex) {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function jellyPixel(span, style, tick, still) {
  const kit = window.FuyuPixelJelly;
  const mood = span.dataset.mood;
  const light = span.closest(".phone")?.dataset.theme !== "dark";
  const spec = kit.PIXEL_STYLES[style];
  const ratio = window.devicePixelRatio || 1;
  const boxHeight = span.clientHeight;
  if (!boxHeight) return;
  const fit = kit.fitPixelGrid(boxHeight, ratio, spec.grids.map((key) => kit.PIXEL_GRIDS[key].height));
  const grid = kit.PIXEL_GRIDS[spec.grids[fit.index]];
  const pose = still ? kit.stillPose(mood) : kit.poseAt(mood, tick + (Number(span.dataset.phase) || 0));
  const pale = light && (mood === "idle" || mood === "sleep");
  const key = JSON.stringify([style, fit.cell, pose, light]);
  if (span.dataset.key === key) return;
  span.dataset.key = key;
  let canvas = span.querySelector("canvas");
  if (!canvas) {
    span.innerHTML = "<canvas></canvas>";
    canvas = span.querySelector("canvas");
  }
  const buffer = kit.composePixelJellyfish(grid, spec.paint, pose, kit.pixelTones(spec.paint, hexRgb(jellyFillOf(mood, light)), light, pale));
  canvas.width = buffer.width;
  canvas.height = buffer.height;
  const context = canvas.getContext("2d");
  const image = context.createImageData(buffer.width, buffer.height);
  image.data.set(buffer.data);
  context.putImageData(image, 0, 0);
  const cell = fit.cell / ratio;
  canvas.style.width = `${buffer.width * cell}px`;
  canvas.style.height = `${buffer.height * cell}px`;
  canvas.style.left = `${Math.round(((span.clientWidth - grid.width * cell) / 2) * ratio) / ratio - buffer.originX * cell}px`;
  canvas.style.top = `${Math.round(((boxHeight - grid.height * cell) / 2) * ratio) / ratio - buffer.originY * cell}px`;
}

let jellyTimer = 0;
let jellyTick = 0;

function paintJellies(style) {
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const spans = [...document.querySelectorAll(".fj")];
  clearInterval(jellyTimer);
  for (const span of spans) {
    span.dataset.key = "";
    span.dataset.style = style;
    if (style === "vector") span.innerHTML = jellySvg(span.dataset.mood, span.closest(".phone")?.dataset.theme !== "dark");
    else jellyPixel(span, style, jellyTick, still);
  }
  if (style === "vector" || still) return;
  jellyTimer = setInterval(() => {
    jellyTick += 1;
    for (const span of spans) if (span.isConnected) jellyPixel(span, style, jellyTick, false);
  }, window.FuyuPixelJelly.PIXEL_TICK_MS);
}
