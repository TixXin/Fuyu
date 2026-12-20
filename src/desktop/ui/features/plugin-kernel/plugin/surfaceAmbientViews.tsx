import { useSyncExternalStore } from "react";
import {
  Activity,
  AlertCircle,
  Bell,
  Calendar,
  Check,
  Clock,
  ExternalLink,
  Folder,
  Info,
  ListTodo,
  Mail,
  MessageSquare,
  Moon,
  Music,
  Palette,
  Pause,
  Phone,
  Play,
  Rocket,
  SkipForward,
  Sparkles,
  Sun,
  Timer,
  Video,
  Zap,
  type LucideIcon,
} from "lucide-react";
import type { IslandSurfaceGlowTone } from "@fuyu/plugin-services";
import {
  SURFACE_TRAIL_ACTION,
  type ActivePluginSurfaceSideRow,
  type ActivePluginSurfaceTrail,
} from "../islandSurfaceBridge";
import { runIslandAction } from "../useIslandContributions";

export const SURFACE_ICONS: Readonly<Record<string, LucideIcon>> = {
  activity: Activity,
  alert: AlertCircle,
  bell: Bell,
  calendar: Calendar,
  check: Check,
  clock: Clock,
  "external-link": ExternalLink,
  folder: Folder,
  info: Info,
  "list-todo": ListTodo,
  mail: Mail,
  "message-square": MessageSquare,
  moon: Moon,
  music: Music,
  open: ExternalLink,
  palette: Palette,
  pause: Pause,
  phone: Phone,
  play: Play,
  rocket: Rocket,
  "skip-forward": SkipForward,
  sparkles: Sparkles,
  sun: Sun,
  timer: Timer,
  video: Video,
  zap: Zap,
};

let currentTrail: ActivePluginSurfaceTrail | null = null;
const trailListeners = new Set<() => void>();

export function setActiveSurfaceTrail(next: ActivePluginSurfaceTrail | null) {
  if (
    currentTrail?.plugin === next?.plugin &&
    currentTrail?.icon === next?.icon &&
    currentTrail?.label === next?.label &&
    currentTrail?.command === next?.command &&
    currentTrail?.tone === next?.tone
  ) {
    return;
  }
  currentTrail = next;
  for (const listener of [...trailListeners]) listener();
}

function subscribeTrail(listener: () => void) {
  trailListeners.add(listener);
  return () => trailListeners.delete(listener);
}

function readTrail() {
  return currentTrail;
}

let currentSideRows: readonly ActivePluginSurfaceSideRow[] = [];
const sideRowListeners = new Set<() => void>();

export function setActiveSurfaceSideRows(next: readonly ActivePluginSurfaceSideRow[]) {
  if (
    currentSideRows.length === next.length &&
    currentSideRows.every(
      (item, idx) =>
        item.item === next[idx].item &&
        item.plugin === next[idx].plugin &&
        item.icon === next[idx].icon &&
        item.text === next[idx].text &&
        item.label === next[idx].label &&
        item.command === next[idx].command &&
        item.actionId === next[idx].actionId &&
        item.page === next[idx].page &&
        item.tone === next[idx].tone,
    )
  ) {
    return;
  }
  currentSideRows = next;
  for (const listener of [...sideRowListeners]) listener();
}

function subscribeSideRows(listener: () => void) {
  sideRowListeners.add(listener);
  return () => sideRowListeners.delete(listener);
}

function readSideRows() {
  return currentSideRows;
}

export function useActiveSurfaceSideRows(): readonly ActivePluginSurfaceSideRow[] {
  return useSyncExternalStore(subscribeSideRows, readSideRows, readSideRows);
}

function toneClass(prefix: string, tone?: IslandSurfaceGlowTone): string {
  return tone ? ` ${prefix}--${tone}` : "";
}

export function SurfaceGlyph({ icon, size = 12 }: { icon: string; size?: number }) {
  const Icon = SURFACE_ICONS[icon.toLowerCase()];
  return Icon ? <Icon size={size} strokeWidth={2} aria-hidden="true" /> : <span className="plugin-surface-line__dot" aria-hidden="true" />;
}

export function SurfaceTrailButton() {
  const trail = useSyncExternalStore(subscribeTrail, readTrail, readTrail);
  if (!trail) return null;
  return (
    <button
      type="button"
      className={`plugin-surface-trail${toneClass("plugin-surface-trail", trail.tone)}`}
      aria-label={trail.label}
      data-tooltip={trail.label}
      data-plugin={trail.plugin}
      data-icon={trail.icon}
      onClick={(event) => {
        event.stopPropagation();
        runIslandAction(SURFACE_TRAIL_ACTION);
      }}
    >
      <SurfaceGlyph icon={trail.icon} size={12} />
    </button>
  );
}

export function SurfaceSideRowCell({
  row,
  onOpenPage,
}: {
  row: ActivePluginSurfaceSideRow;
  onOpenPage: (page: string) => void;
}) {
  return (
    <button
      type="button"
      className={`island-side-cell plugin-surface-side-row${toneClass("plugin-surface-side-row", row.tone)}`}
      aria-label={row.label}
      data-tooltip={row.label}
      data-plugin={row.plugin}
      onClick={(event) => {
        event.stopPropagation();
        if (row.actionId && runIslandAction(row.actionId)) return;
        if (row.page) onOpenPage(row.page);
      }}
    >
      <span className="plugin-surface-side-row__icon" aria-hidden="true">
        <SurfaceGlyph icon={row.icon} size={11} />
      </span>
      <span className="plugin-surface-side-row__text">{row.text}</span>
    </button>
  );
}
