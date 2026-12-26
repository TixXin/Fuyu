import { useState } from "react";
import { Apple, ArrowUpRight, Bell, Download, Inbox, Minimize2, Monitor, Music, Play, Sparkles, Star } from "lucide-react";
import { IslandSandbox, type SandboxScenario } from "./sandbox/IslandSandbox";
import { RELEASE_URLS, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { MARKET_PLUGINS } from "../data/pluginsData";
import { useAnimatedNumber, type LiveSiteStats } from "../utils/liveStats";
import { getSiteUrl, type VisitorOs } from "../utils/sitePrefs";
import { sfx } from "../utils/sfx";
import "./HeroStage.css";

interface HeroStageProps {
  lang: Lang;
  visitorOs: VisitorOs;
  stats: LiveSiteStats;
  liveMood: JellyMood;
  onChangeMood: (m: JellyMood) => void;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
  onOpenCinema: () => void;
  onOpenMacGuide: () => void;
}

export function HeroStage({
  lang,
  visitorOs,
  stats,
  liveMood,
  onChangeMood,
  jellyStyle,
  onChangeJellyStyle,
  onOpenCinema,
  onOpenMacGuide,
}: HeroStageProps) {
  const zh = lang === "zh";
  const isMac = visitorOs === "macos";
  const shownStars = useAnimatedNumber(stats.stars, 1100);
  const shownDownloads = useAnimatedNumber(stats.downloads, 1400);
  const locale = zh ? "zh-CN" : "en-US";
  const [activeScenario, setActiveScenario] = useState<SandboxScenario>("agent");
  const [scenarioRequest, setScenarioRequest] = useState<{ kind: SandboxScenario; seq: number } | null>(null);

  const primaryHref = isMac ? stats.macDirectUrl : stats.winDirectUrl;
  const compactUpdates =
    stats.updates >= 10000
      ? zh
        ? `${(stats.updates / 10000).toFixed(1)} 万`
        : `${(stats.updates / 1000).toFixed(1)}k`
      : stats.updates.toLocaleString(locale);

  const triggerScenario = (kind: SandboxScenario) => {
    if (kind === "popup") sfx.ping();
    else if (kind === "collapsed") sfx.collapse();
    else sfx.expand();
    setActiveScenario(kind);
    setScenarioRequest((prev) => ({ kind, seq: (prev?.seq ?? 0) + 1 }));
  };

  const scenarios: Array<{ id: SandboxScenario; icon: typeof Sparkles; zh: string; en: string }> = [
    { id: "agent", icon: Sparkles, zh: "AI 命令审批", en: "AI Approval" },
    { id: "music", icon: Music, zh: "音乐与歌词", en: "Lyrics" },
    { id: "popup", icon: Bell, zh: "模拟来消息", en: "Message Pop" },
    { id: "shelf", icon: Inbox, zh: "文件中转站", en: "File Shelf" },
    { id: "collapsed", icon: Minimize2, zh: "收起条形态", en: "Collapsed Bar" },
  ];

  return (
    <section id="top" className="keynote-hero">
      <div className="hero-studio-light" aria-hidden="true" />

      <div className="container">
        <div className="hero-copy">
          <a
            href={getSiteUrl(lang, "/releases/")}
            target="_blank"
            rel="noreferrer"
            className="hero-kicker-pill"
            onClick={() => sfx.click()}
          >
            <span className="hk-ver mono">v{stats.version}</span>
            <span>{zh ? "Windows 10/11 & macOS 15+ · AGPL-3.0 开源" : "Windows 10/11 & macOS 15+ · AGPL-3.0 Open Source"}</span>
            <ArrowUpRight size={12} />
          </a>

          <h1 className="hero-headline">
            {zh ? (
              <>
                一座留白的小岛，
                <span className="hero-headline-dim">由你定义它的模样。</span>
              </>
            ) : (
              <>
                A little island.
                <span className="hero-headline-dim"> Yours to shape.</span>
              </>
            )}
          </h1>

          <p className="hero-sub">
            {zh
              ? "浮屿是屏幕顶端的一座开源小岛。待办、音乐、消息、剪贴板与更多来自社区的插件，任你挑选，慢慢搭成自己喜欢的样子。"
              : "Fuyu is an open-source island at the top of your screen. Pick the tools you love, from tasks, music, messages and clipboard history to plugins built by the community."}
          </p>

          <div className="hero-actions">
            <a
              href={primaryHref}
              className="btn btn-solid"
              onClick={() => sfx.approve()}
            >
              {isMac ? <Apple size={15} /> : <Monitor size={15} />}
              <span>
                {isMac
                  ? zh ? `下载 macOS 版 v${stats.version}` : `Download macOS v${stats.version}`
                  : zh ? `下载 Windows 版 v${stats.version}` : `Download Windows v${stats.version}`}
              </span>
            </a>

            {!isMac ? (
              <a
                href={RELEASE_URLS.msStore}
                target="_blank"
                rel="noreferrer"
                className="btn btn-outline"
                onClick={() => sfx.click()}
              >
                <Download size={14} />
                <span>Microsoft Store</span>
              </a>
            ) : (
              <button
                type="button"
                className="btn btn-outline"
                onClick={() => {
                  sfx.expand();
                  onOpenMacGuide();
                }}
              >
                <span>{zh ? "Mac 3 分钟放行教程" : "3-Min macOS Guide"}</span>
              </button>
            )}

            <a
              href={getSiteUrl(lang, "/plugins/")}
              target="_blank"
              rel="noreferrer"
              className="btn btn-outline"
              onClick={() => sfx.click()}
            >
              <span>{zh ? "探索插件市场" : "Explore plugins"}</span>
              <ArrowUpRight size={14} />
            </a>

            <button
              type="button"
              className="btn btn-subtle"
              onClick={() => {
                sfx.expand();
                onOpenCinema();
              }}
            >
              <Play size={14} />
              <span>{zh ? "43 秒实机影片" : "43s Film"}</span>
            </button>
          </div>

          <div className="hero-channels">
            {isMac ? (
              <>
                <span>{zh ? "Apple 芯片 · macOS 15+" : "Apple Silicon · macOS 15+"}</span>
                <i>·</i>
                <a href={stats.winDirectUrl} onClick={() => sfx.click()}>
                  {zh ? "Windows 安装包" : "Windows Installer"}
                </a>
                <i>·</i>
                <a href={RELEASE_URLS.msStore} target="_blank" rel="noreferrer" onClick={() => sfx.click()}>
                  Microsoft Store
                </a>
                <i>·</i>
                <a href={RELEASE_URLS.windows} target="_blank" rel="noreferrer" onClick={() => sfx.click()}>
                  GitHub Releases
                </a>
              </>
            ) : (
              <>
                <span>{zh ? "Microsoft Store 版由微软签名，免 SmartScreen 拦截" : "Microsoft Store build is signed & auto-updated"}</span>
                <i>·</i>
                <a href={stats.macDirectUrl} onClick={() => sfx.click()}>
                  {zh ? "macOS 版（Apple 芯片）" : "macOS (Apple Silicon)"}
                </a>
                <i>·</i>
                <button
                  type="button"
                  className="hero-inline-btn"
                  onClick={() => {
                    sfx.click();
                    onOpenMacGuide();
                  }}
                >
                  {zh ? "Mac 安装教程" : "Mac Guide"}
                </button>
                <i>·</i>
                <a href={RELEASE_URLS.windows} target="_blank" rel="noreferrer" onClick={() => sfx.click()}>
                  GitHub
                </a>
              </>
            )}
          </div>

          <div className="hero-proof-strip" aria-label="Community statistics">
            <a href={RELEASE_URLS.github} target="_blank" rel="noreferrer" className="proof-item">
              <Star size={12} />
              <strong className="mono">{shownStars.toLocaleString(locale)}</strong>
              <span>Star</span>
            </a>
            <span className="proof-sep" aria-hidden="true" />
            <a
              href={getSiteUrl(lang, "/releases/")}
              target="_blank"
              rel="noreferrer"
              className="proof-item"
              title={zh ? `另有 ${stats.updates.toLocaleString(locale)} 次应用内自动更新检查` : `Plus ${stats.updates.toLocaleString(locale)} in-app update checks`}
            >
              <strong className="mono">{shownDownloads.toLocaleString(locale)}</strong>
              <span>{zh ? "次下载" : "downloads"}</span>
            </a>
            <span className="proof-sep" aria-hidden="true" />
            <a href={getSiteUrl(lang, "/releases/")} target="_blank" rel="noreferrer" className="proof-item">
              <strong className="mono">{compactUpdates}</strong>
              <span>{zh ? "更新检查" : "update checks"}</span>
            </a>
            <span className="proof-sep" aria-hidden="true" />
            <a href={getSiteUrl(lang, "/releases/")} target="_blank" rel="noreferrer" className="proof-item">
              <strong className="mono">{stats.releaseCount}</strong>
              <span>{zh ? "个版本" : "releases"}</span>
            </a>
            <span className="proof-sep" aria-hidden="true" />
            <a href="#plugins" className="proof-item" onClick={() => sfx.click()}>
              <strong className="mono">{MARKET_PLUGINS.length}</strong>
              <span>{zh ? "款插件" : "plugins"}</span>
            </a>
            {stats.online !== null && (
              <>
                <span className="proof-sep" aria-hidden="true" />
                <span className="proof-item is-live">
                  <i className="proof-live-dot" />
                  <strong className="mono">{stats.online}</strong>
                  <span>{zh ? "人在看" : "online"}</span>
                </span>
              </>
            )}
          </div>
        </div>

        <div className="hero-sandbox-bar">
          <span className="hsb-live-tag">
            <i />
            {zh ? "下方桌面可直接交互 · 挑一个场景试试" : "Live Interactive Sandbox · Pick a Scenario"}
          </span>
          <div className="hsb-pills">
            {scenarios.map((sc) => {
              const Icon = sc.icon;
              return (
                <button
                  key={sc.id}
                  type="button"
                  className={activeScenario === sc.id ? "active" : ""}
                  onClick={() => triggerScenario(sc.id)}
                >
                  <Icon size={12} />
                  <span>{zh ? sc.zh : sc.en}</span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="hero-stage-mount">
          <IslandSandbox
            lang={lang}
            liveMood={liveMood}
            onChangeMood={onChangeMood}
            jellyStyle={jellyStyle}
            onChangeJellyStyle={onChangeJellyStyle}
            scenarioRequest={scenarioRequest}
          />
        </div>
      </div>
    </section>
  );
}
