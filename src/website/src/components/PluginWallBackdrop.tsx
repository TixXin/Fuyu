import type { CSSProperties } from "react";
import {
  Activity,
  AlarmClock,
  BatteryCharging,
  BookOpen,
  CalendarDays,
  CheckCircle2,
  CircleDollarSign,
  CloudSun,
  Cpu,
  Droplets,
  GitBranch,
  Globe,
  HardDrive,
  HeartPulse,
  Home,
  LayoutGrid,
  ListChecks,
  Music,
  Package,
  Plus,
  Rss,
  Server,
  Sparkles,
  Timer,
  TrendingUp,
  Tv,
} from "lucide-react";
import type { Lang } from "../data/siteData";
import { WALL_ROWS, type WallCardItem, type WallIconKey } from "../data/pluginIdeas";
import "./PluginWallBackdrop.css";

interface PluginWallBackdropProps {
  lang: Lang;
}

const ICON_MAP: Record<WallIconKey, typeof CloudSun> = {
  weather: CloudSun,
  pomodoro: Timer,
  monitor: Activity,
  alarm: AlarmClock,
  clock: Globe,
  countdown: CalendarDays,
  launcher: LayoutGrid,
  music: Music,
  digest: ListChecks,
  ring: CheckCircle2,
  github: GitBranch,
  usb: HardDrive,
  heart: HeartPulse,
  mcp: Cpu,
  slurm: Server,
  fx: CircleDollarSign,
  water: Droplets,
  home: Home,
  parcel: Package,
  rss: Rss,
  book: BookOpen,
  schedule: CalendarDays,
  ci: Sparkles,
  anime: Tv,
  stock: TrendingUp,
  battery: BatteryCharging,
};

function renderWidget(item: WallCardItem, zh: boolean) {
  const reading = zh ? item.readingZh : item.readingEn;
  const widget = item.widget || "text";

  if (widget === "bars") {
    return (
      <div className="pw-widget">
        <span className="pw-bars">
          <i /><i /><i /><i /><i />
        </span>
        <span className="pw-reading">{reading}</span>
      </div>
    );
  }

  if (widget === "ring") {
    const pct = item.progress ?? 68;
    return (
      <div className="pw-widget">
        <svg className="pw-ring" viewBox="0 0 36 36" aria-hidden="true">
          <circle cx="18" cy="18" r="14" />
          <circle
            className="pw-ring-val"
            cx="18"
            cy="18"
            r="14"
            pathLength={100}
            style={{ "--p": pct } as CSSProperties}
          />
        </svg>
        <span className="pw-reading mono">{reading}</span>
      </div>
    );
  }

  if (widget === "spark") {
    return (
      <div className="pw-widget">
        <svg className="pw-spark" viewBox="0 0 96 28" aria-hidden="true">
          <path d="M2 22 L16 18 L28 20 L42 10 L56 14 L70 7 L84 11 L94 6" />
        </svg>
        <span className="pw-reading mono">{reading}</span>
      </div>
    );
  }

  if (widget === "dot") {
    return (
      <div className="pw-widget">
        <span className="pw-dot" />
        <span className="pw-reading mono">{reading}</span>
      </div>
    );
  }

  if (widget === "checks") {
    return (
      <div className="pw-widget">
        <span className="pw-checks">
          <i className="is-done" />
          <i className="is-done" />
          <i />
        </span>
        <span className="pw-reading">{reading}</span>
      </div>
    );
  }

  if (widget === "lines") {
    return (
      <div className="pw-widget">
        <span className="pw-lines">
          <i /><i /><i />
        </span>
        <span className="pw-reading">{reading}</span>
      </div>
    );
  }

  return (
    <div className="pw-widget">
      <span className="pw-reading">{reading}</span>
    </div>
  );
}

function renderCard(item: WallCardItem, key: string, zh: boolean) {
  const Icon = ICON_MAP[item.icon];
  const title = zh ? item.titleZh : item.titleEn;

  if (item.kind === "idea") {
    return (
      <div key={key} className="pw-tile pw-tile-idea" style={{ "--h": item.hue } as CSSProperties}>
        <div className="pw-head">
          <span className="pw-icon">
            <Icon size={15} />
          </span>
          <span className="pw-name">{title}</span>
        </div>
        <div className="pw-foot">
          <span className="pw-badge">{zh ? "等你来写" : "Build yours"}</span>
          <Plus size={14} className="pw-plus" />
        </div>
      </div>
    );
  }

  return (
    <div key={key} className="pw-tile pw-tile-real" style={{ "--h": item.hue } as CSSProperties}>
      <div className="pw-head">
        <span className="pw-icon">
          <Icon size={15} />
        </span>
        <span className="pw-name">{title}</span>
        <span className="pw-badge">{zh ? "现成" : "Ready"}</span>
      </div>
      {renderWidget(item, zh)}
    </div>
  );
}

export function PluginWallBackdrop({ lang }: PluginWallBackdropProps) {
  const zh = lang === "zh";

  return (
    <div className="pw-sticky-layer" aria-hidden="true">
      <div className="pw-sticky-frame">
        <div className="pw-wall">
          <div className="pw-tilt">
            {WALL_ROWS.map((row, rowIdx) => (
              <div
                key={rowIdx}
                className={`pw-row ${row.reverse ? "pw-row-rev" : ""}`}
                style={{ "--speed": `${row.speedSec}s` } as CSSProperties}
              >
                <div className="pw-track">
                  {row.items.map((item, idx) => renderCard(item, `a-${rowIdx}-${idx}`, zh))}
                </div>
                <div className="pw-track">
                  {row.items.map((item, idx) => renderCard(item, `b-${rowIdx}-${idx}`, zh))}
                </div>
                <div className="pw-track">
                  {row.items.map((item, idx) => renderCard(item, `c-${rowIdx}-${idx}`, zh))}
                </div>
              </div>
            ))}
          </div>
        </div>
        <div className="pw-veil" />
      </div>
      <div className="pw-zone-fade-top" />
      <div className="pw-zone-fade-bottom" />
    </div>
  );
}
