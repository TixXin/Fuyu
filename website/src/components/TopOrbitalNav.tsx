import { Volume2, VolumeX } from "lucide-react";
import { FuyuAppIcon } from "./JellyfishAvatar";
import { RELEASE_URLS, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";
import "./TopOrbitalNav.css";

interface TopOrbitalNavProps {
  lang: Lang;
  onToggleLang: () => void;
  sfxOn: boolean;
  onToggleSfx: () => void;
}

export function TopOrbitalNav({
  lang,
  onToggleLang,
  sfxOn,
  onToggleSfx,
}: TopOrbitalNavProps) {
  const zh = lang === "zh";

  return (
    <header className="keynote-nav">
      <div className="keynote-nav-inner">
        <a href="#top" className="kn-brand" onClick={() => sfx.click()}>
          <FuyuAppIcon size={24} />
          <span>{zh ? "浮屿" : "Fuyu"}</span>
        </a>

        <nav className="kn-links" aria-label="Primary">
          <a href="#top" onClick={() => sfx.click()}>{zh ? "在线体验" : "Interactive"}</a>
          <a href="#agents" onClick={() => sfx.click()}>{zh ? "AI 代理" : "Agents"}</a>
          <a href="#capabilities" onClick={() => sfx.click()}>{zh ? "性能与能力" : "Craft"}</a>
          <a href="#plugins" onClick={() => sfx.click()}>{zh ? "插件生态" : "Plugins"}</a>
          <a href="#download" onClick={() => sfx.click()}>{zh ? "下载" : "Download"}</a>
        </nav>

        <div className="kn-actions">
          <button
            type="button"
            className="kn-ghost-btn"
            onClick={() => {
              onToggleSfx();
              if (!sfxOn) sfx.ping();
            }}
            title={zh ? (sfxOn ? "关闭微交互音效" : "开启微交互音效") : sfxOn ? "Mute SFX" : "Enable SFX"}
            aria-label="Toggle Sound"
          >
            {sfxOn ? <Volume2 size={14} /> : <VolumeX size={14} />}
          </button>

          <button
            type="button"
            className="kn-ghost-btn mono"
            onClick={() => {
              sfx.click();
              onToggleLang();
            }}
          >
            {zh ? "EN" : "中文"}
          </button>

          <a
            href={RELEASE_URLS.windows}
            target="_blank"
            rel="noreferrer"
            className="kn-dl-pill"
            onClick={() => sfx.click()}
          >
            {zh ? "免费下载" : "Download"}
          </a>
        </div>
      </div>
    </header>
  );
}
