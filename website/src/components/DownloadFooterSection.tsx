import { useState } from "react";
import { Download, Monitor, Apple, Terminal, GitBranch, MessageCircle, ArrowUp, Copy, Check, Play } from "lucide-react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import { COMMUNITY_QRS, RELEASE_URLS, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface DownloadFooterSectionProps {
  lang: Lang;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
  onOpenCinema: () => void;
}

export function DownloadFooterSection({
  lang,
  liveMood,
  jellyStyle,
  onOpenCinema,
}: DownloadFooterSectionProps) {
  const zh = lang === "zh";
  const [guideOpen, setGuideOpen] = useState(false);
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

  return (
    <>
      <section id="download" className="section download-section">
        <div className="container">
          <div className="section-header">
            <div className="hud-tag">
              <span className="hud-tag-dot" />
              <span>FIG 05 // DEPLOY & COMMUNITY</span>
            </div>
            <h2 className="section-title">
              {zh ? "把浮屿挂上你的屏幕顶部" : "Launch Fuyu on Your Top Edge."}
            </h2>
            <p className="section-sub">
              {zh
                ? "免费开源、支持应用内自动更新。选择你的操作系统，3 分钟完成部署，并欢迎扫码加入用户交流群。"
                : "Free, open-source (AGPL-3.0), with built-in auto-updates. Pick your OS and join the community."}
            </p>
          </div>

          <div className="download-grid">
            <div className="glass-panel hud-corners dl-card">
              <div className="dl-card-head">
                <span className="dl-os-icon"><Monitor size={22} /></span>
                <div>
                  <h3>Windows 10 / 11</h3>
                  <span className="mono dl-arch">x64 · _x64-setup.exe</span>
                </div>
              </div>
              <p>
                {zh
                  ? "原生支持微信 / QQ / 邮件实时消息内容、全套系统提示 HUD、17 家 AI Agent 审批与应用内自动更新。"
                  : "Full native support for IM content alerts, system HUDs, 17 AI Agent hooks & auto-updates."}
              </p>
              <div className="dl-tip">
                {zh
                  ? "提示：安装包暂未购买代码签名，SmartScreen 提示时点击「更多信息 → 仍要运行」即可。"
                  : "Tip: Unsigned open-source build — click More info → Run anyway on SmartScreen."}
              </div>
              <a
                href={RELEASE_URLS.windows}
                target="_blank"
                rel="noreferrer"
                className="btn btn-primary dl-cta"
                onClick={() => sfx.approve()}
              >
                <Download size={16} />
                <span>{zh ? "下载 Windows 安装包" : "Download for Windows"}</span>
              </a>
            </div>

            <div className="glass-panel hud-corners dl-card">
              <div className="dl-card-head">
                <span className="dl-os-icon dl-os-mac"><Apple size={22} /></span>
                <div>
                  <h3>macOS 15+</h3>
                  <span className="mono dl-arch">Apple Silicon · _aarch64.dmg</span>
                </div>
              </div>
              <p>
                {zh
                  ? "深度贴合刘海屏形态，支持菜单栏像素水母同步、系统权限向导、SSH 远程代理与多屏 DPI 自适应。"
                  : "Native notch fusion, pixel jellyfish menu bar sync, guided onboarding & multi-DPI scaling."}
              </p>
              <button
                type="button"
                className="dl-guide-toggle mono"
                onClick={() => {
                  sfx.click();
                  setGuideOpen((v) => !v);
                }}
              >
                {guideOpen
                  ? zh ? "▾ 收起 Mac 首次放行 3 步指南" : "▾ Hide 3-step macOS first-run guide"
                  : zh ? "▸ 查看 Mac 首次打开放行步骤（约 3 分钟）" : "▸ View 3-step macOS first-run guide"}
              </button>
              {guideOpen && (
                <ol className="mac-guide-steps">
                  <li>{zh ? "从 Releases 下载最新带 _aarch64.dmg 的安装包，将 Fuyu 拖入「应用程序」。" : "Download the latest _aarch64.dmg from Releases and drag Fuyu into Applications."}</li>
                  <li>{zh ? "首次打开若提示未签名，前往「系统设置 → 隐私与安全性」点击「仍要打开」。" : "If Gatekeeper prompts, open System Settings → Privacy & Security and click Open Anyway."}</li>
                  <li>{zh ? "跟随岛屿内的新手向导授权辅助功能与屏幕录制，即刻启用完整体验。" : "Follow the built-in onboarding checklist to grant Accessibility & Screen Recording permissions."}</li>
                </ol>
              )}
              <a
                href={RELEASE_URLS.macos}
                target="_blank"
                rel="noreferrer"
                className="btn btn-cyber dl-cta"
                onClick={() => sfx.approve()}
              >
                <Download size={16} />
                <span>{zh ? "前往 Releases 下载 DMG" : "Download macOS DMG"}</span>
              </a>
            </div>
          </div>

          <div className="source-build-bar glass-panel">
            <div className="source-label mono">
              <Terminal size={14} /> {zh ? "从源码构建" : "BUILD FROM SOURCE"}
            </div>
            <code className="mono">{sourceCmd}</code>
            <button type="button" className="btn btn-ghost scaffold-copy" onClick={handleCopySrc}>
              {copiedSrc ? <Check size={14} /> : <Copy size={14} />}
              <span>{copiedSrc ? (zh ? "已复制" : "Copied") : (zh ? "复制" : "Copy")}</span>
            </button>
          </div>

          <div className="community-qr-deck glass-panel">
            <div className="community-qr-info">
              <span className="mono panel-kicker">COMMUNITY // OPEN SOURCE</span>
              <h3>{zh ? "加入浮屿交流群，一起完善这座小岛" : "Join the Fuyu Builders Community"}</h3>
              <p>
                {zh
                  ? "反馈问题、晒自定义主题、讨论 v3 插件开发，或先看看三支由真实前端渲染的官方宣传片。"
                  : "Share themes, build v3 plugins, report issues, or watch our 3 official real-UI promo reels."}
              </p>
              <div className="community-cta-row">
                <button
                  type="button"
                  className="btn btn-cyber scaffold-copy"
                  onClick={() => {
                    sfx.expand();
                    onOpenCinema();
                  }}
                >
                  <Play size={14} />
                  <span>{zh ? "播放 3 支官方实机宣传片" : "Watch 3 Official Reels"}</span>
                </button>
                <a href={RELEASE_URLS.discord} target="_blank" rel="noreferrer" className="btn btn-ghost scaffold-copy">
                  <MessageCircle size={14} /> Discord
                </a>
                <a href={RELEASE_URLS.qq} target="_blank" rel="noreferrer" className="btn btn-ghost scaffold-copy">
                  QQ 610594458
                </a>
              </div>
            </div>

            <div className="community-qr-cards">
              <div className="qr-card">
                <img src={COMMUNITY_QRS.wechat} alt={zh ? "微信交流群二维码" : "WeChat Group QR"} />
                <span className="mono">{zh ? "微信用户交流群" : "WeChat Group"}</span>
              </div>
              <div className="qr-card">
                <img src={COMMUNITY_QRS.qq} alt={zh ? "QQ 交流群二维码" : "QQ Group QR"} />
                <span className="mono">{zh ? "QQ 群 · 610594458" : "QQ · 610594458"}</span>
              </div>
            </div>
          </div>
        </div>
      </section>

      <footer className="site-footer">
        <div className="divider-beam" />
        <div className="container footer-inner">
          <div className="footer-left">
            <div className="footer-brand">
              <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={36} trackCursor={false} />
              <div>
                <strong>{zh ? "浮屿 Fuyu" : "Fuyu Island"}</strong>
                <p>{zh ? "一座开源的屏幕顶部效率小岛 · AGPL-3.0" : "Open-source top-edge efficiency island · AGPL-3.0"}</p>
              </div>
            </div>
          </div>

          <div className="footer-links">
            <a href={RELEASE_URLS.github} target="_blank" rel="noreferrer"><GitBranch size={14} /> GitHub</a>
            <a href={RELEASE_URLS.plugins} target="_blank" rel="noreferrer">{zh ? "插件市场" : "Plugin Market"}</a>
            <a href={RELEASE_URLS.cordis} target="_blank" rel="noreferrer">tauri-cordis</a>
            <a href={RELEASE_URLS.discord} target="_blank" rel="noreferrer"><MessageCircle size={14} /> Discord</a>
            <a href={RELEASE_URLS.issues} target="_blank" rel="noreferrer">{zh ? "反馈问题" : "Issues"}</a>
          </div>

          <button
            type="button"
            className="tuck-top-pill mono"
            onClick={() => {
              sfx.collapse();
              window.scrollTo({ top: 0, behavior: "smooth" });
            }}
          >
            <ArrowUp size={14} />
            <span>{zh ? "用完，它自己收回去" : "Tuck & Return to Top"}</span>
          </button>
        </div>
      </footer>
    </>
  );
}
