import { githubProfileUrl, hashName } from "./contributorsData.ts";
import type { CodeContributor, ContributorsDataset, IsleKind, IsleLayout, IsleNode, LocalizedText } from "./types.ts";

const GOLDEN_ANGLE = 2.399963229728653;

interface RawIsleCandidate {
  id: string;
  name: string;
  kind: IsleKind;
  tierLevel: 0 | 1 | 2 | 3;
  score: number;
  commits: number;
  issues: number;
  feedback: number;
  firstDate: string;
  avatar: string | null;
  role?: LocalizedText;
  summary?: LocalizedText;
  githubUrl: string | null;
}

function isleTierForCode(item: CodeContributor): 0 | 1 | 2 {
  if (item.tier === "origin" || item.tier === "maintainer") return 0;
  if (item.tier === "core" || item.commits >= 20) return 1;
  return 2;
}

function isleSizeFor(tierLevel: 0 | 1 | 2 | 3, narrow: boolean): number {
  if (narrow) {
    if (tierLevel === 0) return 54;
    if (tierLevel === 1) return 44;
    if (tierLevel === 2) return 36;
    return 30;
  }
  if (tierLevel === 0) return 64;
  if (tierLevel === 1) return 52;
  if (tierLevel === 2) return 42;
  return 34;
}

function footprintOf(candidate: RawIsleCandidate, size: number, showLabel: boolean): { halfW: number; halfH: number } {
  const haloR = size / 2 + 6;
  const labelW = showLabel ? Math.min(106, Math.max(58, candidate.name.length * 6.5 + 18)) : 0;
  const halfW = Math.max(haloR, labelW / 2) + 4;
  const halfH = haloR + (showLabel ? 16 : 6);
  return { halfW, halfH };
}

function floatTiming(id: string): { durationSec: number; delaySec: number } {
  const h = hashName(id);
  const durationSec = Number((5.2 + (h % 24) * 0.1).toFixed(1));
  const delaySec = Number((-((h >>> 5) % 50) * 0.1).toFixed(1));
  return { durationSec, delaySec };
}

function overlaps(ax: number, ay: number, ahw: number, ahh: number, bx: number, by: number, bhw: number, bhh: number, gap: number): boolean {
  return Math.abs(ax - bx) < ahw + bhw + gap && Math.abs(ay - by) < ahh + bhh + gap;
}

export function buildIsleLayout(dataset: ContributorsDataset, narrow = false): IsleLayout {
  const widthPx = narrow ? 360 : 720;
  const padX = narrow ? 12 : 18;
  const padTop = narrow ? 18 : 22;
  const padBottom = 26;
  const gap = narrow ? 4 : 6;
  const minHeight = narrow ? 300 : 320;

  const candidates: RawIsleCandidate[] = [];
  for (const item of dataset.codeContributors) {
    candidates.push({
      id: item.id,
      name: item.login,
      kind: item.tier,
      tierLevel: isleTierForCode(item),
      score: item.commits * 10 + item.issues * 2,
      commits: item.commits,
      issues: item.issues,
      feedback: 0,
      firstDate: item.firstDate,
      avatar: item.avatar,
      role: item.role,
      summary: item.summary,
      githubUrl: githubProfileUrl(item.login),
    });
  }
  for (const item of dataset.reporters) {
    const tierLevel: 2 | 3 = item.issues >= 3 ? 2 : 3;
    candidates.push({
      id: `reporter:${item.id}`,
      name: item.login,
      kind: "reporter",
      tierLevel,
      score: item.issues,
      commits: 0,
      issues: item.issues,
      feedback: 0,
      firstDate: item.firstDate,
      avatar: item.avatar,
      summary: item.summary,
      githubUrl: githubProfileUrl(item.login),
    });
  }
  for (const item of dataset.groupMembers) {
    const tierLevel: 2 | 3 = item.feedback >= 3 ? 2 : 3;
    candidates.push({
      id: `group:${item.id}`,
      name: item.name,
      kind: "group",
      tierLevel,
      score: item.feedback,
      commits: 0,
      issues: 0,
      feedback: item.feedback,
      firstDate: item.firstDate,
      avatar: item.avatar,
      githubUrl: null,
    });
  }

  const origin = candidates.find((item) => item.kind === "origin") ?? null;
  const maintainer = candidates.find((item) => item.kind === "maintainer") ?? null;
  const others = candidates
    .filter((item) => item !== origin && item !== maintainer)
    .sort((a, b) => a.tierLevel - b.tierLevel || b.score - a.score || a.id.localeCompare(b.id));

  const nodes: IsleNode[] = [];
  const centerY = narrow ? 96 : 112;

  const place = (candidate: RawIsleCandidate, xPx: number, yPx: number, showLabel: boolean): IsleNode => {
    const size = isleSizeFor(candidate.tierLevel, narrow);
    const { halfW, halfH } = footprintOf(candidate, size, showLabel);
    const { durationSec, delaySec } = floatTiming(candidate.id);
    const node: IsleNode = {
      id: candidate.id,
      name: candidate.name,
      kind: candidate.kind,
      tierLevel: candidate.tierLevel,
      commits: candidate.commits,
      issues: candidate.issues,
      feedback: candidate.feedback,
      firstDate: candidate.firstDate,
      avatar: candidate.avatar,
      ...(candidate.role ? { role: candidate.role } : {}),
      ...(candidate.summary ? { summary: candidate.summary } : {}),
      githubUrl: candidate.githubUrl,
      showLabel,
      xPct: Number(((xPx / widthPx) * 100).toFixed(2)),
      xPx: Math.round(xPx),
      yPx: Math.round(yPx),
      size,
      halfW,
      halfH,
      durationSec,
      delaySec,
    };
    nodes.push(node);
    return node;
  };

  let originPos: { xPct: number; yPx: number } | null = null;
  let maintainerPos: { xPct: number; yPx: number } | null = null;

  if (origin && maintainer) {
    const oNode = place(origin, widthPx * (narrow ? 0.32 : 0.38), centerY + 4, true);
    const mNode = place(maintainer, widthPx * (narrow ? 0.68 : 0.62), centerY - 4, true);
    originPos = { xPct: oNode.xPct, yPx: oNode.yPx };
    maintainerPos = { xPct: mNode.xPct, yPx: mNode.yPx };
  } else if (origin) {
    const oNode = place(origin, widthPx * 0.5, centerY, true);
    originPos = { xPct: oNode.xPct, yPx: oNode.yPx };
  } else if (maintainer) {
    const mNode = place(maintainer, widthPx * 0.5, centerY, true);
    maintainerPos = { xPct: mNode.xPct, yPx: mNode.yPx };
  }

  const cx = widthPx * 0.5;
  const aspectX = narrow ? 0.95 : 1.38;
  const aspectY = narrow ? 1.15 : 0.92;
  const spread = narrow ? 19 : 24;

  for (let idx = 0; idx < others.length; idx += 1) {
    const candidate = others[idx];
    const showLabel = candidate.tierLevel <= 2 || others.length <= 24;
    const size = isleSizeFor(candidate.tierLevel, narrow);
    const { halfW, halfH } = footprintOf(candidate, size, showLabel);
    const baseRadius = candidate.tierLevel === 1 ? (narrow ? 76 : 112) : candidate.tierLevel === 2 ? (narrow ? 102 : 144) : (narrow ? 124 : 168);
    const angleSeed = ((hashName(candidate.id) % 360) * Math.PI) / 180;

    let chosenX = cx;
    let chosenY = centerY + 120;
    let found = false;

    for (let step = 0; step < 1800; step += 1) {
      const radius = baseRadius + Math.sqrt(step) * spread;
      const angle = angleSeed + step * GOLDEN_ANGLE;
      const x = cx + Math.cos(angle) * radius * aspectX;
      const y = centerY + Math.sin(angle) * radius * aspectY;
      if (x < padX + halfW || x > widthPx - padX - halfW) continue;
      if (y < padTop + halfH) continue;
      let hit = false;
      for (const existing of nodes) {
        if (overlaps(x, y, halfW, halfH, existing.xPx, existing.yPx, existing.halfW, existing.halfH, gap)) {
          hit = true;
          break;
        }
      }
      if (!hit) {
        chosenX = x;
        chosenY = y;
        found = true;
        break;
      }
    }

    if (!found) {
      const bottom = nodes.reduce((max, item) => Math.max(max, item.yPx + item.halfH), centerY);
      chosenX = padX + halfW + ((idx * 67) % Math.max(1, widthPx - (padX + halfW) * 2));
      chosenY = bottom + halfH + gap + 8;
    }

    place(candidate, chosenX, chosenY, showLabel);
  }

  const maxBottom = nodes.reduce((max, item) => Math.max(max, item.yPx + item.halfH), 0);
  const heightPx = Math.max(minHeight, Math.ceil(maxBottom + padBottom));
  return { widthPx, heightPx, nodes, originPos, maintainerPos };
}
