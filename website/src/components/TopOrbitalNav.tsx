import { Volume2, VolumeX, Sparkles, Globe, Download, Cpu } from "lucide-react";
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
}: TopOrbitalNavProps) {
  const zh = lang === "zh";
  const moodMeta = JELLY_MOOD_META[liveMood];

  return (
    <header className="orbital-nav">
      <div className="orbital-nav-inner">
        <a
          href="#top"
          className="nav-brand"
          onClick={() => sfx.click()}
        >
          <FuyuAppIcon size={32} />
          <span className="nav-brand-text">
            <strong>{zh ? "浮屿" : "Fuyu"}</strong>
            <span className="mono">OS // 0.3.15</span>
          </span>
        </a>

        <button
          type="button"
          className="nav-live-island"
          onClick={() => {
            sfx.expand();
            onJumpSandbox();
          }}
          title={zh ? "点击前往全功能岛屿沙盒" : "Jump to Live Interactive Island Sandbox"}
        >
          <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={24} trackCursor={false} />
          <span className="nav-island-divider" />
          <span className="nav-island-telemetry">
            <span className="nav-island-dot" style={{ background: moodMeta.color, boxShadow: `0 0 8px ${moodMeta.color}` }} />
            <span className="nav-island-text">{liveStatusText}</span>
          </span>
          {musicPlaying && (
            <span className="nav-island-eq" aria-hidden="true">
              <i />
              <i />
              <i />
              <i />
            </span>
          )}
          <span className="nav-island-pill mono">{zh ? "体验岛屿" : "LIVE LAB"}</span>
        </button>

        <nav className="nav-links" aria-label="Primary">
          <a href="#sandbox" onClick={() => sfx.click()}>{zh ? "在线体验" : "Sandbox"}</a>
          <a href="#agents" onClick={() => sfx.click()}>{zh ? "AI 矩阵" : "Agents"}</a>
          <a href="#capabilities" onClick={() => sfx.click()}>{zh ? "核心能力" : "Features"}</a>
          <a href="#plugins" onClick={() => sfx.click()}>{zh ? "插件生态" : "Plugins"}</a>
        </nav>

        <div className="nav-actions">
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
            title={zh ? (ecoMotion ? "恢复完整科幻动效" : "开启减弱动效 / 省电模式") : ecoMotion ? "Full Motion" : "Eco Motion"}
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
      </div>
    </header>
  );
}
