import { useState } from "react";
import { Volume2, VolumeX, Sparkles, Globe, Download, Cpu, Play, Layers, Radio } from "lucide-react";
import { FuyuAppIcon, JellyfishAvatar } from "./JellyfishAvatar";
import { JELLY_MOOD_META, RELEASE_URLS, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";
import "./TopOrbitalNav.css";

interface TopOrbitalNavProps {
  lang: Lang;
  onToggleLang: () => void;
  sfxOn: boolean;
  onToggleSfx: () => void;
  ecoMotion: boolean;
  onToggleEco: () => void;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
  liveStatusText: string;
  musicPlaying: boolean;
  onJumpSandbox: () => void;
  onOpenCinema: () => void;
}

export function TopOrbitalNav({
  lang,
  onToggleLang,
  sfxOn,
  onToggleSfx,
  ecoMotion,
  onToggleEco,
  liveMood,
  jellyStyle,
  liveStatusText,
  musicPlaying,
  onJumpSandbox,
  onOpenCinema,
}: TopOrbitalNavProps) {
  const zh = lang === "zh";
  const [notchOpen, setNotchOpen] = useState(false);
  const moodMeta = JELLY_MOOD_META[liveMood];

  return (
    <header className="orbital-nav">
      <div className="orbital-nav-side orbital-nav-left">
        <a href="#top" className="nav-brand" onClick={() => sfx.click()}>
          <FuyuAppIcon size={30} />
          <span className="nav-brand-text">
            <strong>{zh ? "浮屿" : "Fuyu"}</strong>
            <span className="mono">v0.3.15</span>
          </span>
        </a>
        <nav className="nav-links" aria-label="Primary">
          <a href="#sandbox" onClick={() => sfx.click()}>{zh ? "在线实机" : "Sandbox"}</a>
          <a href="#agents" onClick={() => sfx.click()}>{zh ? "AI 矩阵" : "Agents"}</a>
          <a href="#capabilities" onClick={() => sfx.click()}>{zh ? "核心能力" : "Features"}</a>
          <a href="#plugins" onClick={() => sfx.click()}>{zh ? "插件生态" : "Plugins"}</a>
        </nav>
      </div>

      <div
        className={`top-notch-island ${notchOpen ? "is-open" : ""}`}
        onMouseEnter={() => setNotchOpen(true)}
        onMouseLeave={() => setNotchOpen(false)}
      >
        <span className="notch-ear notch-ear-left" aria-hidden="true" />
        <span className="notch-ear notch-ear-right" aria-hidden="true" />

        <button
          type="button"
          className="top-notch-bar"
          onClick={() => {
            sfx.expand();
            setNotchOpen((v) => !v);
          }}
        >
          <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={24} trackCursor={false} />
          <span className="top-notch-text">
            <span className="top-notch-dot" style={{ background: moodMeta.color, boxShadow: `0 0 8px ${moodMeta.color}` }} />
            <span className="top-notch-marquee">{liveStatusText}</span>
          </span>
          {musicPlaying ? (
            <span className="nav-island-eq" aria-hidden="true">
              <i />
              <i />
              <i />
              <i />
              <i />
            </span>
          ) : (
            <span className="mono top-notch-idle">IDLE</span>
          )}
        </button>

        {notchOpen && (
          <div className="top-notch-drawer">
            <button
              type="button"
              className="notch-quick-btn"
              onClick={() => {
                sfx.expand();
                setNotchOpen(false);
                onJumpSandbox();
              }}
            >
              <Layers size={13} />
              <span>{zh ? "进入完整岛屿沙盒" : "Open Live Sandbox"}</span>
            </button>
            <button
              type="button"
              className="notch-quick-btn"
              onClick={() => {
                sfx.click();
                setNotchOpen(false);
                onOpenCinema();
              }}
            >
              <Play size={13} />
              <span>{zh ? "播放 43s 官方实机片" : "Watch 43s Reel"}</span>
            </button>
            <a
              href="#agents"
              className="notch-quick-btn"
              onClick={() => {
                sfx.click();
                setNotchOpen(false);
              }}
            >
              <Radio size={13} />
              <span>{zh ? "17 家 AI 矩阵" : "17 AI Agents"}</span>
            </a>
          </div>
        )}
      </div>

      <div className="orbital-nav-side orbital-nav-right">
        <button
          type="button"
          className={`nav-icon-btn ${sfxOn ? "active" : ""}`}
          onClick={() => {
            onToggleSfx();
            if (!sfxOn) sfx.ping();
          }}
          title={zh ? (sfxOn ? "关闭微交互音效" : "开启微交互音效") : sfxOn ? "Mute UI SFX" : "Enable UI SFX"}
          aria-label="Toggle UI Sound"
        >
          {sfxOn ? <Volume2 size={15} /> : <VolumeX size={15} />}
        </button>

        <button
          type="button"
          className={`nav-icon-btn ${ecoMotion ? "active" : ""}`}
          onClick={() => {
            sfx.click();
            onToggleEco();
          }}
          title={zh ? (ecoMotion ? "恢复完整动效" : "减弱动效 / 省电") : ecoMotion ? "Full Motion" : "Eco Motion"}
          aria-label="Toggle Reduced Motion"
        >
          {ecoMotion ? <Cpu size={15} /> : <Sparkles size={15} />}
        </button>

        <button
          type="button"
          className="nav-lang-btn mono"
          onClick={() => {
            sfx.click();
            onToggleLang();
          }}
        >
          <Globe size={13} />
          {zh ? "EN" : "中文"}
        </button>

        <a
          href={RELEASE_URLS.windows}
          target="_blank"
          rel="noreferrer"
          className="nav-dl-btn"
          onClick={() => sfx.click()}
        >
          <Download size={14} />
          <span>{zh ? "下载" : "Download"}</span>
        </a>
      </div>
    </header>
  );
}
