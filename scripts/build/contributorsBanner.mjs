import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  BANNER_THEMES,
  collectBannerNodes,
  defaultResizeAvatar,
  FALLBACK_PALETTES,
  hashText,
  HEADER_H,
  initialChar,
  layoutBannerNodes,
  loadEmbeddedAvatars,
  trimLabel,
} from "./contributorsBannerLayout.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(here, "..", "..");

export const BANNER_REL_DIR = "docs/assets/contributors";
export const BANNER_DIR = path.join(ROOT, "docs", "assets", "contributors");
export const BANNER_DARK_FILE = "isles-dark.svg";
export const BANNER_LIGHT_FILE = "isles-light.svg";
export const BANNER_MAX_BYTES = 1024 * 1024;
export const SYSTEM_FONT_STACK = "system-ui, -apple-system, 'Segoe UI', 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', sans-serif";

function escapeXml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function haloGradientId(kind) {
  if (kind === "origin") return "halo-origin";
  if (kind === "core") return "halo-core";
  if (kind === "reporter") return "halo-reporter";
  if (kind === "group") return "halo-group";
  return "halo-default";
}

function renderSparkles(width, height, themeName, t) {
  const parts = [];
  for (let i = 0; i < 34; i += 1) {
    const h = hashText(`spark-${i}`);
    const cx = 24 + (h % (width - 48));
    const cy = HEADER_H + 10 + ((h >>> 7) % (height - HEADER_H - 36));
    const rx = 1.1 + ((h >>> 14) % 18) * 0.12;
    const op = themeName === "dark"
      ? (0.14 + ((h >>> 19) % 36) * 0.01).toFixed(2)
      : (0.28 + ((h >>> 19) % 34) * 0.01).toFixed(2);
    parts.push(`    <circle cx="${cx}" cy="${cy}" r="${rx.toFixed(1)}" fill="${t.sparkle}" fill-opacity="${op}"/>`);
  }
  const sheenY = [HEADER_H + 54, Math.round(height * 0.48), Math.round(height * 0.72), height - 42];
  for (let i = 0; i < sheenY.length; i += 1) {
    const y = sheenY[i];
    const amp = 10 + (i % 2) * 5;
    parts.push(
      `    <path d="M 0 ${y} Q ${width * 0.25} ${y - amp}, ${width * 0.5} ${y} T ${width} ${y}" fill="none" stroke="${t.waveStroke}" stroke-width="1.2"/>`,
    );
  }
  for (let i = 0; i < 8; i += 1) {
    const h = hashText(`glint-${i}`);
    const cx = 70 + (h % (width - 140));
    const cy = HEADER_H + 28 + ((h >>> 8) % (height - HEADER_H - 60));
    const rx = 24 + ((h >>> 15) % 36);
    const ry = 2.6 + ((h >>> 20) % 3) * 0.7;
    const op = themeName === "dark" ? "0.10" : "0.28";
    parts.push(`    <ellipse cx="${cx}" cy="${cy}" rx="${rx}" ry="${ry.toFixed(1)}" fill="${t.sparkle}" fill-opacity="${op}"/>`);
  }
  return parts.join("\n");
}

function renderBadge(node, t) {
  if (!node.badge) return "";
  const isOrigin = node.kind === "origin";
  const isCore = node.kind === "core";
  const textColor = isOrigin ? t.badgeOriginText : isCore ? t.badgeCoreText : t.badgeMaintainerText;
  const strokeColor = isOrigin ? t.badgeOriginStroke : isCore ? t.badgeCoreStroke : t.badgeMaintainerStroke;
  const bx = Math.round(node.r * 0.56);
  const by = Math.round(-node.r - 4);
  return [
    `      <rect x="${bx - 16}" y="${by - 8}" width="32" height="16" rx="8" fill="${t.badgeBg}" stroke="${strokeColor}" stroke-width="1"/>`,
    `      <text x="${bx}" y="${by + 3.2}" text-anchor="middle" font-size="9.5" font-weight="700" fill="${textColor}">${escapeXml(node.badge)}</text>`,
  ].join("\n");
}

function renderNode(node, index, avatarUri, t) {
  const clipId = `av-clip-${index}`;
  const gradId = haloGradientId(node.kind);
  const baseFill = node.kind === "origin" ? t.baseGlowOrigin : node.kind === "group" ? t.baseGlowGroup : t.baseGlow;
  const pal = FALLBACK_PALETTES[hashText(node.name) % FALLBACK_PALETTES.length];
  const r = node.r;
  const outerR = r + 3.2;
  const innerR = r - 1;
  const labelText = trimLabel(node.name);
  const labelW = Math.min(118, Math.max(52, labelText.length * 6.8 + 16));

  const media = avatarUri
    ? `      <image x="${-innerR}" y="${-innerR}" width="${innerR * 2}" height="${innerR * 2}" preserveAspectRatio="xMidYMid slice" clip-path="url(#${clipId})" href="${avatarUri}"/>`
    : [
      `      <circle cx="0" cy="0" r="${innerR}" fill="${pal[0]}"/>`,
      `      <text x="0" y="${Math.round(r * 0.34)}" text-anchor="middle" font-size="${Math.round(r * 0.78)}" font-weight="700" fill="#ffffff">${escapeXml(initialChar(node.name))}</text>`,
    ].join("\n");

  const label = node.showLabel
    ? [
      `      <rect x="${(-labelW / 2).toFixed(1)}" y="${r + 4}" width="${labelW.toFixed(1)}" height="17" rx="8.5" fill="${t.labelBg}" stroke="${t.labelStroke}" stroke-width="0.9"/>`,
      `      <text x="0" y="${r + 15.6}" text-anchor="middle" font-size="10.2" font-weight="600" fill="${t.labelText}">${escapeXml(labelText)}</text>`,
    ].join("\n")
    : "";

  const badge = renderBadge(node, t);
  return [
    `  <g transform="translate(${node.x} ${node.y})">`,
    `    <title>${escapeXml(node.name)}</title>`,
    `    <g class="isle-bob" style="animation-duration:${node.dur}s;animation-delay:${node.delay}s">`,
    `      <ellipse cx="0" cy="${r + 3}" rx="${Math.round(r * 0.88)}" ry="4.5" fill="${baseFill}"/>`,
    `      <circle cx="0" cy="0" r="${outerR}" fill="url(#${gradId})" filter="url(#isle-shadow)"/>`,
    `      <circle cx="0" cy="0" r="${r}" fill="${t.ringInner}"/>`,
    media,
    badge,
    label,
    `    </g>`,
    `  </g>`,
  ].filter(Boolean).join("\n");
}

function renderArc(from, to, color) {
  if (!from || !to) return "";
  const mx = (from.x + to.x) / 2;
  const my = Math.min(from.y, to.y) - 34;
  return `  <path d="M ${from.x} ${from.y} Q ${mx} ${my}, ${to.x} ${to.y}" fill="none" stroke="${color}" stroke-width="1.6" stroke-dasharray="4 5" stroke-opacity="0.62"/>`;
}

export function renderBannerSvg(themeName, { dataset, avatarsDir, pluginContributors = [], resizeAvatar = defaultResizeAvatar }) {
  const t = BANNER_THEMES[themeName] || BANNER_THEMES.dark;
  const candidates = collectBannerNodes(dataset, pluginContributors);
  const layout = layoutBannerNodes(candidates);
  const avatarMap = loadEmbeddedAvatars(layout.nodes, avatarsDir, resizeAvatar);
  const totalCount = candidates.length;

  const clips = layout.nodes.map((node, index) => {
    const innerR = node.r - 1;
    return `    <clipPath id="av-clip-${index}"><circle cx="0" cy="0" r="${innerR}"/></clipPath>`;
  }).join("\n");

  const nodesSvg = layout.nodes.map((node, index) => renderNode(node, index, node.avatar ? avatarMap.get(node.avatar) : null, t)).join("\n");
  const arcs = [
    renderArc(layout.originPos, layout.maintainerPos, t.arcStroke),
    renderArc(layout.maintainerPos, layout.corePos, t.waveStroke),
  ].filter(Boolean).join("\n");

  const countLabel = `${totalCount} 位伙伴 · ${totalCount} Contributors`;
  const countW = Math.max(152, countLabel.length * 7.6 + 26);
  const countX = layout.width - 24 - countW;

  return `<svg xmlns="http://www.w3.org/2000/svg" width="${layout.width}" height="${layout.height}" viewBox="0 0 ${layout.width} ${layout.height}" role="img" aria-label="浮屿群岛 · Contributors (${totalCount})">
  <defs>
    <linearGradient id="ocean-bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="${t.bgStops[0]}"/>
      <stop offset="54%" stop-color="${t.bgStops[1]}"/>
      <stop offset="100%" stop-color="${t.bgStops[2]}"/>
    </linearGradient>
    <radialGradient id="glow-a" cx="20%" cy="16%" r="58%">
      <stop offset="0%" stop-color="${t.glowA}"/>
      <stop offset="100%" stop-color="rgba(0,0,0,0)"/>
    </radialGradient>
    <radialGradient id="glow-b" cx="84%" cy="22%" r="54%">
      <stop offset="0%" stop-color="${t.glowB}"/>
      <stop offset="100%" stop-color="rgba(0,0,0,0)"/>
    </radialGradient>
    <radialGradient id="glow-c" cx="50%" cy="98%" r="52%">
      <stop offset="0%" stop-color="${t.glowC}"/>
      <stop offset="100%" stop-color="rgba(0,0,0,0)"/>
    </radialGradient>
    <linearGradient id="halo-origin" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#f6d884"/>
      <stop offset="100%" stop-color="#74d6ff"/>
    </linearGradient>
    <linearGradient id="halo-core" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#8ee0be"/>
      <stop offset="100%" stop-color="#74d6ff"/>
    </linearGradient>
    <linearGradient id="halo-reporter" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#b694f6"/>
      <stop offset="100%" stop-color="#74d6ff"/>
    </linearGradient>
    <linearGradient id="halo-group" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#ff8fb1"/>
      <stop offset="100%" stop-color="#f2d27a"/>
    </linearGradient>
    <linearGradient id="halo-default" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#74d6ff"/>
      <stop offset="100%" stop-color="#b694f6"/>
    </linearGradient>
    <linearGradient id="horizon-line" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="rgba(0,0,0,0)"/>
      <stop offset="50%" stop-color="${t.horizon}"/>
      <stop offset="100%" stop-color="rgba(0,0,0,0)"/>
    </linearGradient>
    <filter id="isle-shadow" x="-30%" y="-30%" width="160%" height="180%">
      <feDropShadow dx="0" dy="5" stdDeviation="5" flood-color="${t.shadowColor}" flood-opacity="${t.shadowOpacity}"/>
    </filter>
    <clipPath id="card-clip">
      <rect x="0" y="0" width="${layout.width}" height="${layout.height}" rx="20"/>
    </clipPath>
${clips}
  </defs>
  <style>
    text { font-family: ${SYSTEM_FONT_STACK}; }
    @media (prefers-reduced-motion: no-preference) {
      .isle-bob { animation: isleBob 6s ease-in-out infinite; }
    }
    @keyframes isleBob {
      0%, 100% { transform: translateY(0px); }
      50% { transform: translateY(-4px); }
    }
  </style>
  <g clip-path="url(#card-clip)">
    <rect width="${layout.width}" height="${layout.height}" fill="url(#ocean-bg)"/>
    <rect width="${layout.width}" height="${layout.height}" fill="url(#glow-a)"/>
    <rect width="${layout.width}" height="${layout.height}" fill="url(#glow-b)"/>
    <rect width="${layout.width}" height="${layout.height}" fill="url(#glow-c)"/>
${renderSparkles(layout.width, layout.height, themeName, t)}
    <rect x="24" y="${HEADER_H - 2}" width="${layout.width - 48}" height="1" fill="url(#horizon-line)"/>
    <g transform="translate(26 20)">
      <circle cx="16" cy="16" r="15" fill="url(#halo-default)" fill-opacity="0.22" stroke="url(#halo-default)" stroke-width="1.3"/>
      <path d="M 9 16 C 9 10.5, 23 10.5, 23 16 Z" fill="url(#halo-default)"/>
      <path d="M 12 17.5 Q 11 22, 12.5 24 M 16 17.5 Q 16 22.5, 16 24.5 M 20 17.5 Q 21 22, 19.5 24" fill="none" stroke="${t.title}" stroke-width="1.3" stroke-linecap="round" stroke-opacity="0.8"/>
      <text x="42" y="15" font-size="17" font-weight="700" fill="${t.title}">浮屿群岛 · Contributors</text>
      <text x="42" y="32" font-size="11.5" fill="${t.subtitle}">每一座小岛，都曾替浮屿挡过一次浪 · Every isle shapes Fuyu</text>
    </g>
    <g>
      <rect x="${countX}" y="22" width="${countW}" height="28" rx="14" fill="${t.pillBg}" stroke="${t.pillStroke}" stroke-width="1"/>
      <text x="${countX + countW / 2}" y="40" text-anchor="middle" font-size="12" font-weight="600" fill="${t.pillText}">${escapeXml(countLabel)}</text>
    </g>
${arcs}
${nodesSvg}
    <rect x="0.75" y="0.75" width="${layout.width - 1.5}" height="${layout.height - 1.5}" rx="19.5" fill="none" stroke="${t.border}" stroke-width="1.5"/>
  </g>
</svg>
`;
}

export function bannerContentHash(darkSvg, lightSvg) {
  return createHash("sha256").update(darkSvg).update("\0").update(lightSvg).digest("hex").slice(0, 10);
}

function writeIfChanged(filePath, content) {
  if (existsSync(filePath) && readFileSync(filePath, "utf8") === content) return false;
  writeFileSync(filePath, content, "utf8");
  return true;
}

export function generateContributorBanners({
  dataset,
  avatarsDir,
  outDir = BANNER_DIR,
  pluginContributors = [],
  resizeAvatar = defaultResizeAvatar,
  dryRun = false,
} = {}) {
  const darkSvg = renderBannerSvg("dark", { dataset, avatarsDir, pluginContributors, resizeAvatar });
  const lightSvg = renderBannerSvg("light", { dataset, avatarsDir, pluginContributors, resizeAvatar });
  const darkBytes = Buffer.byteLength(darkSvg, "utf8");
  const lightBytes = Buffer.byteLength(lightSvg, "utf8");
  if (darkBytes > BANNER_MAX_BYTES || lightBytes > BANNER_MAX_BYTES) {
    throw new Error(`Banner SVG exceeds 1 MB limit (dark=${darkBytes}, light=${lightBytes})`);
  }
  const darkPath = path.join(outDir, BANNER_DARK_FILE);
  const lightPath = path.join(outDir, BANNER_LIGHT_FILE);
  let changed = false;
  if (!dryRun) {
    mkdirSync(outDir, { recursive: true });
    const darkChanged = writeIfChanged(darkPath, darkSvg);
    const lightChanged = writeIfChanged(lightPath, lightSvg);
    changed = darkChanged || lightChanged;
  }
  return {
    darkPath,
    lightPath,
    darkSvg,
    lightSvg,
    darkBytes,
    lightBytes,
    hash: bannerContentHash(darkSvg, lightSvg),
    changed,
  };
}
