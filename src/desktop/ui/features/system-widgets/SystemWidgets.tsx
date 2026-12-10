import { useState } from "react";
import { Activity, Cpu } from "lucide-react";
import { WidgetFrame } from "../../components/island-widget/WidgetFrame";
import { useTranslation } from "../../i18n";
import type { IslandWidgetProps } from "../plugin-kernel/slots";
import { MemoryTopApps } from "./MemoryTopApps";
import { useSystemStats } from "./statsStore";
export { BatteryWidget } from "./BatteryWidget";

const RING_R = 17;
const RING_LENGTH = 2 * Math.PI * RING_R;

function rateText(bytesPerSecond: number): string {
  if (bytesPerSecond < 1024) return `${Math.round(bytesPerSecond)} B/s`;
  if (bytesPerSecond < 1024 * 1024) return `${(bytesPerSecond / 1024).toFixed(bytesPerSecond < 10 * 1024 ? 1 : 0)} KB/s`;
  return `${(bytesPerSecond / 1024 / 1024).toFixed(1)} MB/s`;
}

function Ring({ share, label, kind, onClick, title }: { share: number | null; label: string; kind: "cpu" | "memory"; onClick?: () => void; title?: string }) {
  const inner = (
    <>
      <div className="sys-ring__circle">
        <svg viewBox="0 0 42 42" aria-hidden="true">
          <circle className="sys-ring__track" cx="21" cy="21" r={RING_R} />
          <circle className="sys-ring__value" cx="21" cy="21" r={RING_R} strokeDasharray={`${(share ?? 0) * RING_LENGTH} ${RING_LENGTH}`} />
        </svg>
        <span>{share === null ? "–" : Math.round(share * 100)}</span>
      </div>
      <span className="sys-ring__label">{label}</span>
    </>
  );
  if (onClick) {
    return (
      <button className="sys-ring sys-ring--button" type="button" data-kind={kind} data-action="open-memory-top" title={title} aria-label={title} onClick={onClick}>
        {inner}
      </button>
    );
  }
  return (
    <div className="sys-ring" data-kind={kind}>
      {inner}
    </div>
  );
}

export function SystemStatusWidget({ size }: Partial<IslandWidgetProps> = {}) {
  const t = useTranslation().islandWidgets;
  const { stats } = useSystemStats();
  const [showTop, setShowTop] = useState(false);
  const memory = stats?.memory ? stats.memory.used / stats.memory.total : null;
  const detailed = size === "m";

  return (
    <WidgetFrame icon={Cpu} title={t.widgets.systemStatus} className={`sys-status${detailed ? " sys-status--detailed" : ""}`}>
      {detailed ? (
        <div className="sys-status__layout">
          <div className="sys-status__rings">
            <Ring share={stats?.cpu ?? null} label={t.content.cpu} kind="cpu" />
            <Ring share={memory} label={t.content.memory} kind="memory" />
          </div>
          <MemoryTopApps />
        </div>
      ) : showTop ? (
        <MemoryTopApps onBack={() => setShowTop(false)} />
      ) : (
        <div className="sys-status__rings">
          <Ring share={stats?.cpu ?? null} label={t.content.cpu} kind="cpu" />
          <Ring share={memory} label={t.content.memory} kind="memory" title={t.system.memoryTop.openHint} onClick={() => setShowTop(true)} />
        </div>
      )}
    </WidgetFrame>
  );
}

export function NetworkWidget() {
  const t = useTranslation().islandWidgets;
  const { stats, downs } = useSystemStats();
  const network = stats?.network ?? null;
  const top = Math.max(1024, ...downs);
  const points = downs.map((value, at) => `${(at / Math.max(1, downs.length - 1)) * 96},${24 - (value / top) * 22}`).join(" ");
  return (
    <WidgetFrame icon={Activity} title={t.widgets.network} className="sys-network">
      <div className="sys-network__rows">
        <span data-way="down">↓ <b>{network ? rateText(network.down) : "–"}</b></span>
        <span data-way="up">↑ <b>{network ? rateText(network.up) : "–"}</b></span>
      </div>
      <svg className="sys-network__spark" viewBox="0 0 96 26" preserveAspectRatio="none" aria-hidden="true">
        {downs.length > 1 ? <polyline points={points} /> : null}
      </svg>
    </WidgetFrame>
  );
}
