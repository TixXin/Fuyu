import { balanceShare } from "../../lib/agent-usage/balance.ts";
import type { AgentUsageRingStyle, AgentUsageShow, AgentUsageSource } from "./agentSettings.ts";
import type { CreditFigures } from "./usage.ts";

export type RingGeometry = {
  size: number;
  iconSize: number;
  strokeWidth: number;
  innerStrokeWidth: number;
};

export type RingArcSpec =
  | { kind: "circle"; cx: number; cy: number; r: number; strokeWidth: number; dash: number; used: number }
  | { kind: "path"; d: string; strokeWidth: number; dash: number; used: number };

const DUAL_HALF_GAP_DEG = 14;
const MULTI_MAX_HALF_GAP_DEG = 13;

export function ringGeometry(style: AgentUsageRingStyle): RingGeometry {
  if (style === "concentric") return { size: 30, iconSize: 13, strokeWidth: 2.3, innerStrokeWidth: 1.65 };
  if (style === "withNumber") return { size: 24, iconSize: 13, strokeWidth: 2.2, innerStrokeWidth: 2.2 };
  return { size: 28, iconSize: 15, strokeWidth: 2.4, innerStrokeWidth: 2.4 };
}

function clampPercent(value: number): number {
  return Math.max(0, Math.min(100, Number.isFinite(value) ? value : 0));
}

function visibleDash(used: number): number {
  const clamped = clampPercent(used);
  if (clamped <= 0) return 0;
  return clamped < 4 ? 3.5 : clamped;
}

function polar(cx: number, cy: number, r: number, deg: number): [number, number] {
  const rad = (deg * Math.PI) / 180;
  return [cx + r * Math.cos(rad), cy + r * Math.sin(rad)];
}

export function ringArcPath(cx: number, cy: number, r: number, startDeg: number, endDeg: number, sweep: 0 | 1): string {
  const [x1, y1] = polar(cx, cy, r, startDeg);
  const [x2, y2] = polar(cx, cy, r, endDeg);
  let delta = sweep === 1 ? (endDeg - startDeg + 360) % 360 : (startDeg - endDeg + 360) % 360;
  if (delta === 0) delta = 360;
  const largeArc = delta > 180 ? 1 : 0;
  return `M ${x1.toFixed(2)} ${y1.toFixed(2)} A ${r.toFixed(2)} ${r.toFixed(2)} 0 ${largeArc} ${sweep} ${x2.toFixed(2)} ${y2.toFixed(2)}`;
}

export function ringArcSpecs(usedValues: readonly number[], style: AgentUsageRingStyle, remaining = false): RingArcSpec[] {
  if (usedValues.length === 0) return [];
  const { size, strokeWidth, innerStrokeWidth } = ringGeometry(style);
  const cx = size / 2;
  const cy = size / 2;
  const radius = (size - strokeWidth) / 2 - 0.3;
  const dashFor = (used: number) => visibleDash(remaining ? Math.max(0, 100 - used) : used);

  if (style === "concentric") {
    const sorted = usedValues.map(clampPercent).sort((a, b) => b - a);
    const outer = sorted[0];
    const specs: RingArcSpec[] = [{ kind: "circle", cx, cy, r: radius, strokeWidth, dash: dashFor(outer), used: outer }];
    if (sorted.length > 1) {
      const inner = sorted[1];
      const innerRadius = radius - strokeWidth - 0.9;
      specs.push({ kind: "circle", cx, cy, r: innerRadius, strokeWidth: innerStrokeWidth, dash: dashFor(inner), used: inner });
    }
    return specs;
  }

  if (style === "multiArc" && usedValues.length >= 3) {
    const count = usedValues.length;
    const step = 360 / count;
    const halfGap = Math.max(4, Math.min(MULTI_MAX_HALF_GAP_DEG, step / 2 - 8));
    return usedValues.map((raw, index) => {
      const used = clampPercent(raw);
      const start = -90 + index * step + halfGap;
      const end = -90 + (index + 1) * step - halfGap;
      return { kind: "path", d: ringArcPath(cx, cy, radius, start, end, 1), strokeWidth, dash: dashFor(used), used };
    });
  }

  if (usedValues.length === 1) {
    const used = clampPercent(usedValues[0]);
    return [{ kind: "circle", cx, cy, r: radius, strokeWidth, dash: dashFor(used), used }];
  }

  const first = clampPercent(usedValues[0]);
  const second = clampPercent(usedValues[1]);
  return [
    { kind: "path", d: ringArcPath(cx, cy, radius, 180 + DUAL_HALF_GAP_DEG, 360 - DUAL_HALF_GAP_DEG, 1), strokeWidth, dash: dashFor(first), used: first },
    { kind: "path", d: ringArcPath(cx, cy, radius, 180 - DUAL_HALF_GAP_DEG, DUAL_HALF_GAP_DEG, 0), strokeWidth, dash: dashFor(second), used: second },
  ];
}

export function ringExtraCount(windowCount: number, style: AgentUsageRingStyle): number {
  return windowCount > 2 && (style === "dualArc" || style === "dockTray") ? windowCount - 2 : 0;
}

export function ringArcColor(source: AgentUsageSource, used: number): string {
  const clamped = clampPercent(used);
  if (clamped >= 95) return "var(--error-text, var(--color-light-needs))";
  if (clamped >= 85) return "var(--color-warning)";
  return `var(--usage-ring-${source}, var(--color-accent))`;
}

export function creditRingActive(credit: CreditFigures): boolean {
  if (credit.kind === "credits") return credit.sevenDay > 0 || credit.today > 0;
  const amount = Number.parseFloat(credit.total);
  return Number.isFinite(amount) && amount > 0;
}

export function creditRingSpec(credit: CreditFigures, style: AgentUsageRingStyle, show: AgentUsageShow = "used"): RingArcSpec {
  const { size, strokeWidth } = ringGeometry(style);
  const center = size / 2;
  const radius = (size - strokeWidth) / 2 - 0.3;
  const balance = show === "remaining" && credit.kind === "credits" ? credit.balance : undefined;
  if (balance && (balance.unlimited || balance.remaining !== null)) {
    const share = balanceShare(balance);
    return { kind: "circle", cx: center, cy: center, r: radius, strokeWidth, dash: share === null ? 0 : visibleDash(share * 100), used: share === null ? 0 : 100 - share * 100 };
  }
  const active = creditRingActive(credit);
  return { kind: "circle", cx: center, cy: center, r: radius, strokeWidth, dash: active ? 100 : 0, used: active ? 50 : 0 };
}

export function creditRingColor(source: AgentUsageSource): string {
  return `var(--usage-ring-${source}, var(--color-accent))`;
}
