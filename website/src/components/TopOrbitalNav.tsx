import { useEffect, useState } from "react";
import { Volume2, VolumeX } from "lucide-react";
import { FuyuAppIcon } from "./JellyfishAvatar";
import type { Lang } from "../data/siteData";
import { getSiteUrl } from "../utils/sitePrefs";
import { sfx } from "../utils/sfx";
import "./TopOrbitalNav.css";

interface TopOrbitalNavProps {
  lang: Lang;
  onToggleLang: () => void;
  sfxOn: boolean;
  onToggleSfx: () => void;
  primaryDownloadUrl: string;
}

const TRACKED_IDS = ["top", "agents", "alerts", "capabilities", "plugins", "download"] as const;

export function TopOrbitalNav({
  lang,
  onToggleLang,
  sfxOn,
  onToggleSfx,
  primaryDownloadUrl,
}: TopOrbitalNavProps) {
  const zh = lang === "zh";
  const [activeId, setActiveId] = useState<string>("top");

  useEffect(() => {
    const sections = TRACKED_IDS.map((id) => document.getElementById(id)).filter(
      (el): el is HTMLElement => Boolean(el),
    );
    if (!sections.length) return;

    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((e) => e.isIntersecting)
          .sort((a, b) => b.intersectionRatio - a.intersectionRatio);
        if (visible[0]?.target.id) {
          setActiveId(visible[0].target.id);
        }
      },
      { rootMargin: "-30% 0px -50% 0px", threshold: [0, 0.15, 0.4] },
    );

    for (const sec of sections) observer.observe(sec);
    return () => observer.disconnect();
  }, []);

  const navItems = [
    { id: "top", zh: "在线体验", en: "Interactive" },
    { id: "agents", zh: "AI 代理", en: "Agents" },
    { id: "alerts", zh: "提示音", en: "Alerts" },
    { id: "capabilities", zh: "轻量与能力", en: "Craft" },
    { id: "plugins", zh: "插件生态", en: "Plugins" },
    { id: "download", zh: "下载", en: "Download" },
  ];

  return (
    <header className="keynote-nav">
      <div className="keynote-nav-inner">
        <a href="#top" className="kn-brand" onClick={() => sfx.click()}>
          <FuyuAppIcon size={24} />
          <span>{zh ? "浮屿" : "Fuyu"}</span>
        </a>

        <nav className="kn-links" aria-label="Primary">
          {navItems.map((item) => (
            <a
              key={item.id}
              href={`#${item.id}`}
              className={activeId === item.id ? "active" : ""}
              onClick={() => sfx.click()}
            >
              {zh ? item.zh : item.en}
            </a>
          ))}
          <a href={getSiteUrl(lang, "/docs/")} target="_blank" rel="noreferrer" onClick={() => sfx.click()}>
            {zh ? "文档" : "Docs"}
          </a>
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
            href={primaryDownloadUrl}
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
