import {
  Volume2,
  Sun,
  ShieldAlert,
  BatteryCharging,
  CheckCheck,
  ChevronRight,
} from "lucide-react";
import { JellyfishAvatar } from "../JellyfishAvatar";
import type { JellyMood, JellyStyle } from "../../data/siteData";
import type { DemoMessage } from "../../data/sandboxDemo";

export type HudFlash = { label: string; value: number; icon: "vol" | "sun" | "caps" | "priv" | "bat" };

export function StudioHorizon() {
  return (
    <svg className="studio-horizon-art" viewBox="0 0 1200 620" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
      <defs>
        <linearGradient id="dusk-sky" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#0a0d14" />
          <stop offset="56%" stopColor="#121826" />
          <stop offset="80%" stopColor="#1b2333" />
          <stop offset="100%" stopColor="#090b10" />
        </linearGradient>
        <radialGradient id="dusk-glow" cx="50%" cy="68%" r="48%">
          <stop offset="0%" stopColor="rgba(166, 198, 232, 0.16)" />
          <stop offset="100%" stopColor="rgba(166, 198, 232, 0)" />
        </radialGradient>
      </defs>
      <rect width="1200" height="620" fill="url(#dusk-sky)" />
      <rect width="1200" height="620" fill="url(#dusk-glow)" />
      <path d="M0 490 Q240 430 470 476 T940 462 T1200 475 L1200 620 L0 620 Z" fill="#0d111a" opacity="0.82" />
      <path d="M270 505 Q375 432 495 492 Q540 508 585 505 L270 505 Z" fill="#070a11" />
      <line x1="0" y1="505" x2="1200" y2="505" stroke="rgba(255,255,255,0.06)" strokeWidth="1" />
    </svg>
  );
}

export function MacMenubar({ micActive, airpodsPct }: { micActive: boolean; airpodsPct: number }) {
  return (
    <div className="desktop-menubar mono">
      <div className="dm-left">
        <span>  Fuyu</span>
        <span className="dm-muted">File · Edit · View · Window</span>
      </div>
      <div className="dm-right">
        {micActive && <span className="dm-mic-dot" title="Mic Active" />}
        <span>Wi-Fi</span>
        <span>{airpodsPct}%</span>
        <span>10:24</span>
      </div>
    </div>
  );
}

interface CollapsedBarProps {
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
  hudFlash: HudFlash | null;
  barText: string;
  playing: boolean;
  onExpand: () => void;
}

export function CollapsedBar({ liveMood, jellyStyle, hudFlash, barText, playing, onExpand }: CollapsedBarProps) {
  return (
    <button type="button" className="real-collapsed-bar" onClick={onExpand}>
      <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={26} trackCursor={false} />
      {hudFlash ? (
        <span className="real-hud-inline mono">
          {hudFlash.icon === "vol" && <Volume2 size={14} />}
          {hudFlash.icon === "sun" && <Sun size={14} />}
          {hudFlash.icon === "priv" && <ShieldAlert size={14} />}
          {hudFlash.icon === "bat" && <BatteryCharging size={14} />}
          <span>{hudFlash.label}</span>
          <span className="real-hud-track"><i style={{ width: `${hudFlash.value}%` }} /></span>
        </span>
      ) : (
        <span className="real-karaoke-wrap">
          <span className="real-karaoke-dim">{barText}</span>
          <span className="real-karaoke-lit">{barText}</span>
        </span>
      )}
      <span className={`nav-island-eq ${playing ? "" : "paused"}`} aria-hidden="true">
        <i /><i /><i /><i /><i />
      </span>
    </button>
  );
}

interface PopupCardProps {
  zh: boolean;
  popupMsg: DemoMessage;
  onMarkAllRead: () => void;
  onOpenMessages: () => void;
}

export function PopupCard({ zh, popupMsg, onMarkAllRead, onOpenMessages }: PopupCardProps) {
  return (
    <div className="real-popup-card">
      <div className="real-popup-head">
        <strong>{zh ? "新消息" : "New Message"}</strong>
        <div className="real-popup-actions">
          <button type="button" onClick={onMarkAllRead} title={zh ? "全部已读" : "Mark all read"}>
            <CheckCheck size={14} />
          </button>
          <button type="button" onClick={onOpenMessages}>
            {zh ? "全部消息" : "All Messages"} <ChevronRight size={13} />
          </button>
        </div>
      </div>
      <div className="real-popup-row" onClick={onOpenMessages}>
        <img src={popupMsg.icon} alt={popupMsg.app} className="real-brand-img" />
        <div className="real-popup-body">
          <div className="real-popup-meta">
            <strong>{zh ? popupMsg.senderZh : popupMsg.senderEn}</strong>
            <span className="mono">{popupMsg.time}</span>
          </div>
          <p>{zh ? popupMsg.textZh : popupMsg.textEn}</p>
        </div>
      </div>
    </div>
  );
}
