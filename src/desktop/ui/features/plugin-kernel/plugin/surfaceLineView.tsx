import { useEffect, useState, useSyncExternalStore } from "react";
import {
  Activity,
  AlertCircle,
  Bell,
  Calendar,
  Check,
  Clock,
  Info,
  Music,
  Play,
  Rocket,
  Sparkles,
  Timer,
  type LucideIcon,
} from "lucide-react";
import type { IslandSurfaceGlowTone, IslandSurfaceLineSegment } from "@fuyu/plugin-services";
import type { ActivePluginSurfaceLine } from "../islandSurfaceBridge";
import "./surfaceRunner.css";

const SEGMENT_ICONS: Readonly<Record<string, LucideIcon>> = {
  activity: Activity,
  alert: AlertCircle,
  bell: Bell,
  calendar: Calendar,
  check: Check,
  clock: Clock,
  info: Info,
  music: Music,
  play: Play,
  rocket: Rocket,
  sparkles: Sparkles,
  timer: Timer,
};

let currentLine: ActivePluginSurfaceLine | null = null;
const lineListeners = new Set<() => void>();

function sameSegments(a?: readonly IslandSurfaceLineSegment[], b?: readonly IslandSurfaceLineSegment[]): boolean {
  if (a === b) return true;
  if (!a || !b || a.length !== b.length) return false;
  return JSON.stringify(a) === JSON.stringify(b);
}

export function setActiveSurfaceLine(next: ActivePluginSurfaceLine | null) {
  if (
    currentLine?.plugin === next?.plugin &&
    currentLine?.text === next?.text &&
    currentLine?.icon === next?.icon &&
    currentLine?.command === next?.command &&
    currentLine?.lane === next?.lane &&
    sameSegments(currentLine?.segments, next?.segments)
  ) {
    return;
  }
  currentLine = next;
  for (const listener of [...lineListeners]) listener();
}

function subscribeLine(listener: () => void) {
  lineListeners.add(listener);
  return () => lineListeners.delete(listener);
}

function readLine() {
  return currentLine;
}

function toneClass(tone?: IslandSurfaceGlowTone): string {
  return tone ? ` plugin-surface-line__tone--${tone}` : "";
}

function formatCountdown(targetAt: number, now: number): string {
  const sec = Math.max(0, Math.ceil((targetAt - now) / 1_000));
  const mm = Math.floor(sec / 60);
  const ss = String(sec % 60).padStart(2, "0");
  return `${mm}:${ss}`;
}

export function SurfaceLineView() {
  const line = useSyncExternalStore(subscribeLine, readLine, readLine);
  const hasCountdown = Boolean(line?.segments?.some((seg) => seg.kind === "countdown"));
  const [tick, setTick] = useState(() => Date.now());

  useEffect(() => {
    if (!hasCountdown) return;
    setTick(Date.now());
    const timer = window.setInterval(() => setTick(Date.now()), 1_000);
    return () => window.clearInterval(timer);
  }, [hasCountdown]);

  if (!line) return null;
  if (line.segments && line.segments.length > 0) {
    return (
      <span
        className="plugin-surface-line"
        data-plugin={line.plugin}
        data-lane={line.lane}
        data-icon={line.icon || undefined}
      >
        {line.segments.map((segment, index) => {
          if (segment.kind === "icon") {
            const Icon = SEGMENT_ICONS[segment.icon.toLowerCase()];
            return (
              <span
                key={`i-${index}`}
                className={`plugin-surface-line__icon${toneClass(segment.tone)}`}
                data-segment="icon"
                data-icon={segment.icon}
                aria-hidden="true"
              >
                {Icon ? <Icon size={12} strokeWidth={2} /> : <span className="plugin-surface-line__dot" />}
              </span>
            );
          }
          if (segment.kind === "progress") {
            const pct = Math.round(Math.min(1, Math.max(0, segment.value)) * 100);
            return (
              <span key={`p-${index}`} className="plugin-surface-line__progress" data-segment="progress">
                {segment.label ? <span className="plugin-surface-line__seg-label">{segment.label}</span> : null}
                <span className="plugin-surface-line__meter" aria-hidden="true">
                  <span className="plugin-surface-line__meter-fill" style={{ width: `${pct}%` }} />
                </span>
                <span className="plugin-surface-line__value">{pct}%</span>
              </span>
            );
          }
          if (segment.kind === "countdown") {
            return (
              <span key={`c-${index}`} className="plugin-surface-line__countdown" data-segment="countdown">
                {segment.label ? <span className="plugin-surface-line__seg-label">{segment.label}</span> : null}
                <span className="plugin-surface-line__value">{formatCountdown(segment.targetAt, tick)}</span>
              </span>
            );
          }
          return (
            <span key={`t-${index}`} className={`plugin-surface-line__text${toneClass(segment.tone)}`} data-segment="text">
              {segment.text}
            </span>
          );
        })}
      </span>
    );
  }
  return (
    <span className="plugin-surface-line" data-plugin={line.plugin} data-lane={line.lane} data-icon={line.icon || undefined}>
      <span className="plugin-surface-line__text">{line.text}</span>
    </span>
  );
}
