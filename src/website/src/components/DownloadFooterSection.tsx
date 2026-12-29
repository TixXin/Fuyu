import { useState } from "react";
import {
  Apple,
  ArrowUp,
  ArrowUpRight,
  BookOpen,
  Check,
  Copy,
  Download,
  History,
  MessageSquare,
  Monitor,
  Palette,
  Play,
  Puzzle,
  ShieldCheck,
} from "lucide-react";
import { FuyuAppIcon } from "./JellyfishAvatar";
import { COMMUNITY_QRS, PROMO_FILMS, RELEASE_URLS, type Lang } from "../data/siteData";
import { MARKET_PLUGINS } from "../data/pluginsData";
import type { LiveSiteStats } from "../utils/liveStats";
import { getSiteUrl, type VisitorOs } from "../utils/sitePrefs";
import { sfx } from "../utils/sfx";
import "./DownloadEnhancements.css";

interface DownloadFooterSectionProps {
  lang: Lang;
  visitorOs: VisitorOs;
  stats: LiveSiteStats;
  onOpenCinema: (filmIdx?: number) => void;
  onOpenMacGuide: () => void;
}

export function DownloadFooterSection({
  lang,
  visitorOs,
  stats,
  onOpenCinema,
  onOpenMacGuide,
}: DownloadFooterSectionProps) {
  const zh = lang === "zh";
  const [copiedSrc, setCopiedSrc] = useState(false);

  const sourceCmd = "git clone https://github.com/TixXin/fuyu.git && cd fuyu && pnpm install && pnpm tauri dev";

  const handleCopySrc = () => {
    sfx.approve();
    setCopiedSrc(true);
    if (navigator.clipboard) {
      void navigator.clipboard.writeText(sourceCmd).catch(() => {});
    }
    window.setTimeout(() => setCopiedSrc(false), 1800);
  };

  const ecoCards = [
    {
      icon: Puzzle,
      titleZh: "插件市场",
      titleEn: "Plugin Market",
      subZh: `${MARKET_PLUGINS.length} 款官方与社区插件 · 标注联网权限`,
      subEn: `${MARKET_PLUGINS.length} audited plugins with offline badges`,
      href: getSiteUrl(lang, "/plugins/"),
    },
    {
      icon: History,
      titleZh: "版本历史",
      titleEn: "Release History",
      subZh: `已发布 ${stats.releaseCount} 个版本 · 支持应用内切换测试版`,
      subEn: `${stats.releaseCount} releases · stable & beta channels`,
      href: getSiteUrl(lang, "/releases/"),
    },
    {
      icon: BookOpen,
      titleZh: "插件开发文档",
      titleEn: "Plugin Docs",
      subZh: "清单、服务、插槽、CLI 与审核规则全参考",
      subEn: "Manifest, services, slots, CLI & audit guide",
      href: getSiteUrl(lang, "/docs/"),
    },
    {
      icon: MessageSquare,
      titleZh: "开源社区",
      titleEn: "Community",
      subZh: "报 Bug、提建议、问用法，直连 GitHub 讨论",
      subEn: "Issues, feature ideas & Q&A synced with GitHub",
      href: getSiteUrl(lang, "/community/"),
    },
  ];

  return (
    <>
      <section id="download" className="chapter">
        <div className="container">
          <div className="dl-header">
            <span className="chapter-eyebrow">{zh ? `获取浮屿 · 当前正式版 v${stats.version}` : `Get Fuyu · Stable v${stats.version}`}</span>
            <h2 className="chapter-title">
              {zh ? (
                <>
                  免费、开源，
                  <span className="chapter-title-muted">三分钟挂上你的屏幕顶部。</span>
                </>
              ) : (
                <>
                  Free and open source.
                  <span className="chapter-title-muted"> Ready in minutes.</span>
                </>
              )}
            </h2>
          </div>

          <div className="dl-two-col">
            <div className={`dl-block ${visitorOs === "windows" ? "is-recommended" : ""}`}>
              <div className="dl-block-head">
                <Monitor size={20} />
                <div>
                  <h3>Windows 10 / 11</h3>
                  <span className="mono">x64 · v{stats.version} · Setup / Store / Portable</span>
                </div>
                {visitorOs === "windows" && (
                  <span className="dl-os-tag">{zh ? "当前系统" : "Your OS"}</span>
                )}
              </div>
              <p>
                {zh
                  ? "完整支持微信、QQ、邮件实时消息内容，17 家 AI Agent 审批、全套系统提示 HUD 与应用内自动更新。"
                  : "Full native support for IM content alerts, 17 AI Agent hooks, system HUDs, and automatic updates."}
              </p>
              <div className="dl-note-box">
                <ShieldCheck size={14} />
                <span>
                  {zh
                    ? "推荐 Microsoft Store：微软官方签名、随商店自动更新、不弹 SmartScreen。官网/GitHub 安装包未购买商业签名，拦截时点「更多信息 → 仍要运行」；另有免安装便携版 _x64-portable.zip。"
                    : "Microsoft Store edition is signed by Microsoft with zero SmartScreen warning. Direct/GitHub installers are unsigned — click More info → Run anyway; portable ZIP also available."}
                </span>
              </div>
              <div className="dl-btn-group">
                <a
                  href={stats.winDirectUrl}
                  className="btn btn-solid"
                  onClick={() => sfx.approve()}
                >
                  <Download size={15} />
                  <span>{zh ? `下载安装包 v${stats.version}` : `Download EXE v${stats.version}`}</span>
                </a>
                <a
                  href={RELEASE_URLS.msStore}
                  target="_blank"
                  rel="noreferrer"
                  className="btn btn-outline"
                  onClick={() => sfx.click()}
                >
                  <span>Microsoft Store</span>
                  <ArrowUpRight size={14} />
                </a>
              </div>
              <div className="dl-sub-links">
                <a href={RELEASE_URLS.windows} target="_blank" rel="noreferrer">
                  {zh ? "GitHub 下载 / 便携版 ZIP" : "GitHub Releases / Portable ZIP"} <ArrowUpRight size={12} />
                </a>
                <a href={getSiteUrl(lang, "/releases/")} target="_blank" rel="noreferrer">
                  {zh ? "全部版本与更新日志" : "All Releases & Changelog"} <ArrowUpRight size={12} />
                </a>
              </div>
            </div>

            <div className={`dl-block ${visitorOs === "macos" ? "is-recommended" : ""}`}>
              <div className="dl-block-head">
                <Apple size={20} />
                <div>
                  <h3>macOS 15+</h3>
                  <span className="mono">Apple Silicon · v{stats.version} · _aarch64.dmg</span>
                </div>
                {visitorOs === "macos" && (
                  <span className="dl-os-tag">{zh ? "当前系统" : "Your OS"}</span>
                )}
              </div>
              <p>
                {zh
                  ? "贴合刘海屏形态，菜单栏同步 7 种水母画风，内置系统权限引导与 SSH 远程代理监控。"
                  : "Seamless notch integration, 7 jellyfish menu bar styles, guided permissions & SSH remote agents."}
              </p>
              <div className="dl-note-box">
                <ShieldCheck size={14} />
                <span>
                  {zh
                    ? "未购苹果公证，首次打开需在「隐私与安全性」放行一次，后续启动与自动更新都不再拦截。"
                    : "Unsigned open-source DMG — allow once in Privacy & Security; future launches and updates run directly."}
                </span>
              </div>
              <div className="dl-btn-group">
                <a
                  href={stats.macDirectUrl}
                  className="btn btn-solid"
                  onClick={() => sfx.approve()}
                >
                  <Download size={15} />
                  <span>{zh ? `下载 DMG v${stats.version}` : `Download DMG v${stats.version}`}</span>
                </a>
                <button
                  type="button"
                  className="btn btn-outline"
                  onClick={() => {
                    sfx.expand();
                    onOpenMacGuide();
                  }}
                >
                  <span>{zh ? "4 步交互式放行演练" : "4-Step Interactive Guide"}</span>
                </button>
              </div>
              <div className="dl-sub-links">
                {stats.macIntelUrl && (
                  <a href={stats.macIntelUrl} onClick={() => sfx.approve()}>
                    {zh ? "Intel Mac 实验版 DMG" : "Intel Mac DMG (experimental)"} <ArrowUpRight size={12} />
                  </a>
                )}
                <a href={RELEASE_URLS.macos} target="_blank" rel="noreferrer">
                  {zh ? "GitHub Releases（含测试版）" : "GitHub Releases (inc. Beta)"} <ArrowUpRight size={12} />
                </a>
                <a href={RELEASE_URLS.macGuideDoc} target="_blank" rel="noreferrer">
                  {zh ? "疑难解答文档" : "macOS Troubleshooting"} <ArrowUpRight size={12} />
                </a>
              </div>
            </div>
          </div>

          <div className="dl-source-row">
            <span className="mono dl-src-tag">{zh ? "源码构建" : "SOURCE"}</span>
            <code className="mono">{sourceCmd}</code>
            <button type="button" className="btn btn-subtle btn-sm" onClick={handleCopySrc}>
              {copiedSrc ? <Check size={13} /> : <Copy size={13} />}
              <span>{copiedSrc ? (zh ? "已复制" : "Copied") : (zh ? "复制" : "Copy")}</span>
            </button>
          </div>

          <div className="eco-portal-grid">
            {ecoCards.map((card) => {
              const Icon = card.icon;
              return (
                <a
                  key={card.titleEn}
                  href={card.href}
                  target="_blank"
                  rel="noreferrer"
                  className="eco-portal-card"
                  onClick={() => sfx.click()}
                >
                  <div className="eco-portal-top">
                    <Icon size={16} />
                    <strong>{zh ? card.titleZh : card.titleEn}</strong>
                    <ArrowUpRight size={14} className="eco-portal-arrow" />
                  </div>
                  <span>{zh ? card.subZh : card.subEn}</span>
                </a>
              );
            })}
          </div>

          <a
            href={getSiteUrl(lang, "/logo/")}
            target="_blank"
            rel="noreferrer"
            className="logo-bounty-strip"
            onClick={() => sfx.click()}
          >
            <span className="logo-bounty-pill">
              <Palette size={13} />
              {zh ? "Logo 征集中" : "Logo Call"}
            </span>
            <span className="logo-bounty-text">
              {zh
                ? "给浮屿画一个正式图标（16–64px 清晰可辨）—— 采用后在软件「设置 → 关于」、官网页脚与发布说明永久署名。"
                : "Design Fuyu's official icon (crisp at 16–64px) — permanent credit in About, website footer & release notes."}
            </span>
            <span className="logo-bounty-cta">
              {zh ? "查看要求与投稿" : "View Brief"} <ArrowUpRight size={14} />
            </span>
          </a>

          <div className="films-community-split">
            <div className="films-list-block">
              <span className="chapter-eyebrow">{zh ? "真实前端渲染 · 官方宣传影片" : "Real-UI Official Films"}</span>
              <div className="films-list">
                {PROMO_FILMS.map((film, idx) => (
                  <button
                    key={film.id}
                    type="button"
                    className="film-row"
                    onClick={() => {
                      sfx.expand();
                      onOpenCinema(idx);
                    }}
                  >
                    <span className="film-play-ico"><Play size={12} /></span>
                    <span className="film-row-text">
                      <strong>{zh ? film.titleZh : film.titleEn}</strong>
                      <em>{zh ? film.descZh : film.descEn}</em>
                    </span>
                    <span className="mono film-dur">{film.duration}</span>
                  </button>
                ))}
              </div>
            </div>

            <div className="community-qr-block">
              <span className="chapter-eyebrow">{zh ? "加入用户交流群" : "Join the Community"}</span>
              <div className="qr-pair">
                <div className="qr-item">
                  <img src={COMMUNITY_QRS.wechat} alt={zh ? "微信交流群" : "WeChat Group"} />
                  <span>{zh ? "微信交流群" : "WeChat Group"}</span>
                </div>
                <div className="qr-item">
                  <img src={COMMUNITY_QRS.qq} alt={zh ? "QQ 群 610594458" : "QQ 610594458"} />
                  <span>QQ 610594458</span>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      <footer className="keynote-footer">
        <div className="container kf-stack">
          <div className="kf-inner">
            <div className="kf-brand">
              <FuyuAppIcon size={22} />
              <span>{zh ? "浮屿 Fuyu · 屏幕顶上的一座开源小岛" : "Fuyu · Lightweight Open-Source Desktop Island"}</span>
            </div>

            <div className="kf-links">
              <a href={getSiteUrl(lang, "/plugins/")} target="_blank" rel="noreferrer">{zh ? "插件市场" : "Plugins"}</a>
              <a href={getSiteUrl(lang, "/releases/")} target="_blank" rel="noreferrer">{zh ? "版本历史" : "Releases"}</a>
              <a href={getSiteUrl(lang, "/docs/")} target="_blank" rel="noreferrer">{zh ? "开发文档" : "Docs"}</a>
              <a href={getSiteUrl(lang, "/community/")} target="_blank" rel="noreferrer">{zh ? "社区" : "Community"}</a>
              <a href={`./privacy/?lang=${lang}`}>{zh ? "隐私政策" : "Privacy"}</a>
              <a href={getSiteUrl(lang, "/logo/")} target="_blank" rel="noreferrer">{zh ? "Logo 征集" : "Logo Call"}</a>
              <a href={RELEASE_URLS.github} target="_blank" rel="noreferrer">GitHub <ArrowUpRight size={12} /></a>
              <a href={RELEASE_URLS.cordis} target="_blank" rel="noreferrer">tauri-cordis</a>
              <a href={RELEASE_URLS.discord} target="_blank" rel="noreferrer">Discord</a>
            </div>

            <button
              type="button"
              className="kf-top-btn"
              onClick={() => {
                sfx.collapse();
                window.scrollTo({ top: 0, behavior: "smooth" });
              }}
            >
              <span>{zh ? "用完，回到顶部" : "Back to top"}</span>
              <ArrowUp size={13} />
            </button>
          </div>

          <div className="kf-lineage">
            <span>
              {zh
                ? "由 TixXin 和 ShengLin1001 共同维护 · AGPL-3.0"
                : "Maintained by TixXin & ShengLin1001 · AGPL-3.0"}
            </span>
          </div>
        </div>
      </footer>
    </>
  );
}
