import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

export const CANVAS_W = 960;
export const HEADER_H = 74;
export const AVATAR_RESIZE_PX = 48;
export const MAX_INLINE_AVATAR_BYTES = 560 * 1024;
const GOLDEN_ANGLE = 2.399963229728653;

export const FALLBACK_PALETTES = [
  ["#0284c7", "#1d4ed8"],
  ["#4f46e5", "#7c3aed"],
  ["#059669", "#0f766e"],
  ["#d97706", "#b45309"],
  ["#db2777", "#7c3aed"],
  ["#0891b2", "#0369a1"],
  ["#2563eb", "#4338ca"],
];

export const BANNER_THEMES = {
  dark: {
    bgStops: ["#07101f", "#0c192d", "#0e2239"],
    glowA: "rgba(0, 194, 255, 0.24)",
    glowB: "rgba(122, 61, 255, 0.20)",
    glowC: "rgba(0, 245, 200, 0.14)",
    border: "rgba(148, 210, 255, 0.18)",
    title: "#f0f7ff",
    subtitle: "#8eb0d4",
    pillBg: "rgba(15, 29, 49, 0.78)",
    pillStroke: "rgba(116, 214, 255, 0.30)",
    pillText: "#bfe6ff",
    waveStroke: "rgba(116, 214, 255, 0.14)",
    sparkle: "#b8e9ff",
    arcStroke: "#f6d884",
    ringInner: "#0b1627",
    labelBg: "rgba(10, 20, 36, 0.84)",
    labelStroke: "rgba(148, 210, 255, 0.24)",
    labelText: "#e6f2ff",
    shadowColor: "#020814",
    shadowOpacity: "0.52",
    baseGlow: "rgba(56, 189, 248, 0.30)",
    baseGlowOrigin: "rgba(246, 216, 132, 0.36)",
    baseGlowGroup: "rgba(255, 143, 177, 0.32)",
    badgeBg: "#0b182c",
    badgeOriginText: "#f6d884",
    badgeOriginStroke: "rgba(246, 216, 132, 0.60)",
    badgeMaintainerText: "#74d6ff",
    badgeMaintainerStroke: "rgba(116, 214, 255, 0.60)",
    badgeCoreText: "#8ee0be",
    badgeCoreStroke: "rgba(142, 224, 190, 0.60)",
    horizon: "rgba(116, 214, 255, 0.28)",
  },
  light: {
    bgStops: ["#dff2ff", "#eef7ff", "#e2f5f2"],
    glowA: "rgba(56, 189, 248, 0.26)",
    glowB: "rgba(139, 92, 246, 0.12)",
    glowC: "rgba(45, 212, 191, 0.20)",
    border: "rgba(14, 116, 184, 0.18)",
    title: "#0d2238",
    subtitle: "#47698a",
    pillBg: "rgba(255, 255, 255, 0.86)",
    pillStroke: "rgba(14, 116, 184, 0.24)",
    pillText: "#134e7a",
    waveStroke: "rgba(14, 132, 199, 0.15)",
    sparkle: "#ffffff",
    arcStroke: "#d99416",
    ringInner: "#ffffff",
    labelBg: "rgba(255, 255, 255, 0.90)",
    labelStroke: "rgba(14, 116, 184, 0.18)",
    labelText: "#102840",
    shadowColor: "#145388",
    shadowOpacity: "0.22",
    baseGlow: "rgba(14, 165, 233, 0.24)",
    baseGlowOrigin: "rgba(217, 148, 22, 0.28)",
    baseGlowGroup: "rgba(236, 72, 153, 0.24)",
    badgeBg: "#ffffff",
    badgeOriginText: "#9a6200",
    badgeOriginStroke: "rgba(217, 148, 22, 0.55)",
    badgeMaintainerText: "#0369a1",
    badgeMaintainerStroke: "rgba(2, 132, 199, 0.50)",
    badgeCoreText: "#0f766e",
    badgeCoreStroke: "rgba(15, 118, 110, 0.50)",
    horizon: "rgba(14, 132, 199, 0.22)",
  },
};

export function hashText(text) {
  let h = 2166136261;
  for (let i = 0; i < text.length; i += 1) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

export function trimLabel(name, maxLen = 15) {
  const chars = [...String(name || "")];
  return chars.length <= maxLen ? chars.join("") : `${chars.slice(0, maxLen - 1).join("")}…`;
}

export function initialChar(name) {
  const trimmed = String(name || "").trim();
  if (!trimmed) return "?";
  const first = [...trimmed][0];
  return /[a-z]/i.test(first) ? first.toUpperCase() : first;
}

function detectMime(filePath, buffer) {
  if (buffer.length >= 3 && buffer[0] === 0xff && buffer[1] === 0xd8 && buffer[2] === 0xff) {
    return "image/jpeg";
  }
  if (buffer.length >= 8 && buffer[0] === 0x89 && buffer[1] === 0x50 && buffer[2] === 0x4e && buffer[3] === 0x47) {
    return "image/png";
  }
  if (buffer.length >= 12 && buffer.subarray(0, 4).toString("ascii") === "RIFF" && buffer.subarray(8, 12).toString("ascii") === "WEBP") {
    return "image/webp";
  }
  return filePath.toLowerCase().endsWith(".jpg") || filePath.toLowerCase().endsWith(".jpeg")
    ? "image/jpeg"
    : "image/png";
}

export function defaultResizeAvatar(filePath, size = AVATAR_RESIZE_PX) {
  const raw = readFileSync(filePath);
  const rawMime = detectMime(filePath, raw);
  if (process.platform !== "darwin") {
    return { bytes: raw, mime: rawMime };
  }
  const workDir = mkdtempSync(path.join(tmpdir(), "fuyu-banner-av-"));
  try {
    const outFile = path.join(workDir, "avatar.jpg");
    const res = spawnSync(
      "/usr/bin/sips",
      ["-s", "format", "jpeg", "-s", "formatOptions", "80", "-z", String(size), String(size), filePath, "--out", outFile],
      { stdio: "ignore" },
    );
    if (res.status === 0 && existsSync(outFile)) {
      const shrunk = readFileSync(outFile);
      if (shrunk.length > 0 && shrunk.length < raw.length) {
        return { bytes: shrunk, mime: "image/jpeg" };
      }
    }
  } catch {
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
  return { bytes: raw, mime: rawMime };
}

export function collectBannerNodes(dataset, pluginContributors = []) {
  const nodes = [];
  const seenGh = new Set();
  for (const item of Array.isArray(dataset?.codeContributors) ? dataset.codeContributors : []) {
    const login = String(item.login || item.id || "").trim();
    if (!login) continue;
    seenGh.add(login.toLowerCase());
    const tier = item.tier || "code";
    const tierLevel = tier === "origin" || tier === "maintainer" ? 0 : tier === "core" || item.commits >= 20 ? 1 : 2;
    const badge = tier === "origin" ? "起源" : tier === "maintainer" ? "主创" : tier === "core" ? "核心" : "";
    nodes.push({
      id: `code:${login}`,
      name: login,
      kind: tier,
      tierLevel,
      badge,
      score: (Number(item.commits) || 0) * 10 + (Number(item.issues) || 0) * 2,
      avatar: item.avatar || null,
    });
  }
  for (const item of Array.isArray(pluginContributors) ? pluginContributors : []) {
    const login = String(item.login || "").trim();
    if (!login || seenGh.has(login.toLowerCase())) continue;
    seenGh.add(login.toLowerCase());
    nodes.push({
      id: `plugin:${login}`,
      name: login,
      kind: "code",
      tierLevel: 2,
      badge: "",
      score: (Number(item.contributions) || 1) * 5,
      avatar: item.avatar || null,
    });
  }
  for (const item of Array.isArray(dataset?.reporters) ? dataset.reporters : []) {
    const login = String(item.login || item.id || "").trim();
    if (!login || seenGh.has(login.toLowerCase())) continue;
    seenGh.add(login.toLowerCase());
    const issues = Number(item.issues) || 1;
    nodes.push({
      id: `reporter:${login}`,
      name: login,
      kind: "reporter",
      tierLevel: issues >= 3 ? 2 : 3,
      badge: "",
      score: issues,
      avatar: item.avatar || null,
    });
  }
  for (const item of Array.isArray(dataset?.groupMembers) ? dataset.groupMembers : []) {
    const name = String(item.name || item.id || "").trim();
    if (!name) continue;
    const feedback = Number(item.feedback) || 1;
    nodes.push({
      id: `group:${item.id || name}`,
      name,
      kind: "group",
      tierLevel: feedback >= 5 ? 2 : 3,
      badge: "",
      score: feedback,
      avatar: item.avatar || null,
    });
  }
  return nodes;
}

function sizeForTier(tierLevel) {
  if (tierLevel === 0) return 58;
  if (tierLevel === 1) return 48;
  if (tierLevel === 2) return 38;
  return 31;
}

function overlaps(a, b, gap) {
  const minDist = a.r + b.r + 9 + gap;
  if (Math.hypot(a.x - b.x, a.y - b.y) < minDist) return true;
  if (!a.showLabel && !b.showLabel) return false;
  return Math.abs(a.x - b.x) < a.hw + b.hw + gap && Math.abs(a.y - b.y) < a.hh + b.hh + gap;
}

function findGridSlot(placed, { padX, padTop, maxSeaY, r, hw, hh, showLabel, gap, centerX, centerY, seed }) {
  const step = 8;
  let best = null;
  let bestScore = Infinity;
  for (let y = padTop + hh; y <= maxSeaY - hh; y += step) {
    for (let x = padX + hw; x <= CANVAS_W - padX - hw; x += step) {
      const box = { x, y, r, hw, hh, showLabel };
      if (placed.some((p) => overlaps(box, p, gap))) continue;
      const dx = (x - centerX) / 2.25;
      const dy = y - centerY;
      const jitter = ((hashText(`${seed}:${x}:${y}`) % 100) - 50) * 0.25;
      const score = Math.hypot(dx, dy) + jitter;
      if (score < bestScore) {
        bestScore = score;
        best = { x, y };
      }
    }
  }
  return best;
}

export function layoutBannerNodes(candidates) {
  const padX = 24;
  const padTop = HEADER_H + 16;
  const padBottom = 22;
  const gap = 5;
  const placed = [];

  const origin = candidates.find((c) => c.kind === "origin") || null;
  const maintainer = candidates.find((c) => c.kind === "maintainer") || null;
  const core = candidates.find((c) => c.kind === "core") || null;
  const pinnedSet = new Set([origin, maintainer, core].filter(Boolean));
  const others = candidates
    .filter((c) => !pinnedSet.has(c))
    .sort((a, b) => a.tierLevel - b.tierLevel || b.score - a.score || a.id.localeCompare(b.id));

  const placeNode = (item, x, y, showLabel) => {
    const size = sizeForTier(item.tierLevel);
    const r = size / 2;
    const labelW = showLabel ? Math.min(116, Math.max(54, trimLabel(item.name).length * 6.8 + 16)) : 0;
    const hw = Math.max(r + 4, labelW / 2) + 2;
    const hh = r + (showLabel ? 16 : 5);
    const h = hashText(item.id);
    const node = {
      ...item,
      x: Math.round(x),
      y: Math.round(y),
      size,
      r,
      hw,
      hh,
      showLabel,
      dur: Number((5.4 + (h % 22) * 0.12).toFixed(2)),
      delay: Number((-((h >>> 5) % 45) * 0.1).toFixed(2)),
    };
    placed.push(node);
    return node;
  };

  const seaHeight = Math.max(366, Math.min(540, 326 + Math.ceil(Math.max(0, candidates.length - 50) / 14) * 40));
  const maxSeaY = HEADER_H + seaHeight;
  const centerX = CANVAS_W * 0.5;
  const centerY = HEADER_H + Math.round(seaHeight * 0.46);
  let originPos = null;
  let maintainerPos = null;
  let corePos = null;

  if (origin && maintainer) {
    originPos = placeNode(origin, centerX - 96, centerY - 22, true);
    maintainerPos = placeNode(maintainer, centerX + 96, centerY - 28, true);
  } else if (origin) {
    originPos = placeNode(origin, centerX, centerY - 22, true);
  } else if (maintainer) {
    maintainerPos = placeNode(maintainer, centerX, centerY - 22, true);
  }
  if (core) {
    corePos = placeNode(core, centerX, centerY + 46, true);
  }

  for (let i = 0; i < others.length; i += 1) {
    const item = others[i];
    const showLabel = item.tierLevel <= 1 || (item.kind === "code" && item.tierLevel === 2);
    const size = sizeForTier(item.tierLevel);
    const r = size / 2;
    const labelW = showLabel ? Math.min(116, Math.max(54, trimLabel(item.name).length * 6.8 + 16)) : 0;
    const hw = Math.max(r + 4, labelW / 2) + 2;
    const hh = r + (showLabel ? 16 : 5);
    const baseR = item.tierLevel === 1 ? 82 : item.tierLevel === 2 ? 96 : 112;
    const seed = ((hashText(item.id) % 360) * Math.PI) / 180;
    let chosenX = centerX;
    let chosenY = centerY + 120;
    let found = false;

    for (let step = 0; step < 2400; step += 1) {
      const dist = baseR + Math.sqrt(step) * 8.6;
      const angle = seed + step * GOLDEN_ANGLE;
      const x = centerX + Math.cos(angle) * dist * 2.18;
      const y = centerY + Math.sin(angle) * dist * 0.78;
      if (x < padX + hw || x > CANVAS_W - padX - hw) continue;
      if (y < padTop + hh || y > maxSeaY - hh) continue;
      const box = { x, y, r, hw, hh, showLabel };
      if (!placed.some((p) => overlaps(box, p, gap))) {
        chosenX = x;
        chosenY = y;
        found = true;
        break;
      }
    }

    if (!found) {
      const slot = findGridSlot(placed, { padX, padTop, maxSeaY, r, hw, hh, showLabel, gap, centerX, centerY, seed: item.id });
      if (slot) {
        chosenX = slot.x;
        chosenY = slot.y;
        found = true;
      }
    }

    if (!found) {
      const bottom = placed.reduce((m, p) => Math.max(m, p.y + p.hh), maxSeaY);
      chosenX = padX + hw + ((i * 73) % Math.max(1, CANVAS_W - (padX + hw) * 2));
      chosenY = bottom + hh + gap + 4;
    }
    placeNode(item, chosenX, chosenY, showLabel);
  }

  const maxBottom = placed.reduce((m, p) => Math.max(m, p.y + p.hh), HEADER_H + 300);
  const height = Math.max(400, Math.ceil(maxBottom + padBottom));
  return { width: CANVAS_W, height, nodes: placed, originPos, maintainerPos, corePos };
}

export function loadEmbeddedAvatars(nodes, avatarsDir, resizeAvatar = defaultResizeAvatar) {
  const map = new Map();
  let totalBytes = 0;
  for (const node of nodes) {
    if (!node.avatar || !avatarsDir) continue;
    if (map.has(node.avatar)) continue;
    const filePath = path.join(avatarsDir, node.avatar);
    if (!existsSync(filePath)) continue;
    const { bytes, mime } = resizeAvatar(filePath, AVATAR_RESIZE_PX);
    if (!bytes || bytes.length === 0) continue;
    if (totalBytes + bytes.length > MAX_INLINE_AVATAR_BYTES) continue;
    totalBytes += bytes.length;
    map.set(node.avatar, `data:${mime};base64,${bytes.toString("base64")}`);
  }
  return map;
}
