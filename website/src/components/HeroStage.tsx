import { Apple, ArrowUpRight, Download, Monitor, Play, Star } from "lucide-react";
import { IslandSandbox } from "./sandbox/IslandSandbox";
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

  const primaryHref = isMac ? stats.macDirectUrl : stats.winDirectUrl;

  return (
    <section id="top" className="keynote-hero">
      <div className="hero-studio-light" aria-hidden="true" />

      <div className="container">
        <div className="hero-copy">
          <p className="hero-kicker">
            {zh
              ? `浮屿 Fuyu v${stats.version} · Windows 10/11 & macOS 15+ · AGPL-3.0 开源`
              : `Fuyu v${stats.version} · Windows 10/11 & macOS 15+ · AGPL-3.0 Open Source`}
          </p>

          <h1 className="hero-headline">
            {zh ? (
              <>
                一座岛，
                <span className="hero-headline-dim">收下桌面的零碎。</span>
              </>
            ) : (
              <>
                One island.
                <span className="hero-headline-dim"> Every desktop signal.</span>
              </>
            )}
          </h1>

          <p className="hero-sub">
            {zh
              ? "待办、音乐歌词、消息、剪贴板、翻译与 17 家 AI Agent 状态监控。平时隐在屏幕顶端，需要时丝滑展开，用完自己收回去。"
              : "Todos, synced lyrics, unified messages, clipboard, translation, and 17 AI Agents — resting quietly at the top of your screen."}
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
                <span>{zh ? "Microsoft Store" : "Microsoft Store"}</span>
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
              <Star size={13} />
              <strong className="mono">{shownStars.toLocaleString(locale)}</strong>
              <span>{zh ? "GitHub Star" : "Stars"}</span>
              <ArrowUpRight size={12} />
            </a>
            <span className="proof-sep" aria-hidden="true" />
            <a href={getSiteUrl(lang, "/releases/")} target="_blank" rel="noreferrer" className="proof-item">
              <strong className="mono">{shownDownloads.toLocaleString(locale)}</strong>
              <span>
                {zh
                  ? `次下载（另有 ${stats.updates.toLocaleString(locale)} 次更新检查）`
                  : `downloads (+${stats.updates.toLocaleString(locale)} auto-updates)`}
              </span>
            </a>
            <span className="proof-sep" aria-hidden="true" />
            <a href={getSiteUrl(lang, "/releases/")} target="_blank" rel="noreferrer" className="proof-item">
              <strong className="mono">{stats.releaseCount}</strong>
              <span>{zh ? "个已发布版本" : "releases"}</span>
            </a>
            <span className="proof-sep" aria-hidden="true" />
            <a href="#plugins" className="proof-item" onClick={() => sfx.click()}>
              <strong className="mono">{MARKET_PLUGINS.length}</strong>
              <span>{zh ? "个市场插件" : "market plugins"}</span>
            </a>
            {stats.online !== null && (
              <>
                <span className="proof-sep" aria-hidden="true" />
                <span className="proof-item is-live">
                  <i className="proof-live-dot" />
                  <strong className="mono">{stats.online}</strong>
                  <span>{zh ? "人正在看" : "online"}</span>
                </span>
              </>
            )}
          </div>
        </div>

        <div className="hero-stage-mount">
          <IslandSandbox
            lang={lang}
            liveMood={liveMood}
            onChangeMood={onChangeMood}
            jellyStyle={jellyStyle}
            onChangeJellyStyle={onChangeJellyStyle}
          />
        </div>
      </div>
    </section>
  );
}
