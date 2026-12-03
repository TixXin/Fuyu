import { useState } from "react";
import { Download, Monitor, Apple, Play, Copy, Check, ArrowUp, ArrowUpRight } from "lucide-react";
import { FuyuAppIcon } from "./JellyfishAvatar";
import { COMMUNITY_QRS, PROMO_FILMS, RELEASE_URLS, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface DownloadFooterSectionProps {
  lang: Lang;
  onOpenCinema: (filmIdx?: number) => void;
}

export function DownloadFooterSection({ lang, onOpenCinema }: DownloadFooterSectionProps) {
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
      <section id="download" className="chapter">
        <div className="container">
          <div className="dl-header">
            <span className="chapter-eyebrow">{zh ? "获取浮屿" : "Get Fuyu"}</span>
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
            <div className="dl-block">
              <div className="dl-block-head">
                <Monitor size={20} />
                <div>
                  <h3>Windows 10 / 11</h3>
                  <span className="mono">x64 · _x64-setup.exe</span>
                </div>
              </div>
              <p>
                {zh
                  ? "完整支持微信、QQ、邮件实时消息内容，17 家 AI Agent 审批、全套系统提示 HUD 与应用内自动更新。"
                  : "Full native support for IM content alerts, 17 AI Agent hooks, system HUDs, and automatic updates."}
              </p>
              <span className="dl-note">
                {zh
                  ? "安装包未购买商业签名，SmartScreen 提示时点击「更多信息 → 仍要运行」。"
                  : "Unsigned open-source installer — click More info → Run anyway on SmartScreen."}
              </span>
              <a
                href={RELEASE_URLS.windows}
                target="_blank"
                rel="noreferrer"
                className="btn btn-solid"
                onClick={() => sfx.approve()}
              >
                <Download size={15} />
                <span>{zh ? "下载 Windows 版" : "Download for Windows"}</span>
              </a>
            </div>

            <div className="dl-block">
              <div className="dl-block-head">
                <Apple size={20} />
                <div>
                  <h3>macOS 15+</h3>
                  <span className="mono">Apple Silicon · _aarch64.dmg</span>
                </div>
              </div>
              <p>
                {zh
                  ? "贴合刘海屏形态，菜单栏同步 7 种水母画风，内置系统权限引导与 SSH 远程代理监控。"
                  : "Seamless notch integration, pixel jellyfish menu bar sync, guided permission setup & SSH remote agents."}
              </p>
              <button
                type="button"
                className="dl-guide-btn"
                onClick={() => {
                  sfx.click();
                  setGuideOpen((v) => !v);
                }}
              >
                {guideOpen
                  ? zh ? "收起首次打开放行步骤 ↑" : "Hide macOS first-run steps ↑"
                  : zh ? "查看 Mac 首次打开放行步骤（约 3 分钟）↓" : "View 3-step macOS first-run guide ↓"}
              </button>
              {guideOpen && (
                <ol className="dl-guide-list">
                  <li>{zh ? "下载最新带 _aarch64.dmg 的版本，将 Fuyu 拖进「应用程序」。" : "Download the latest _aarch64.dmg and drag Fuyu into Applications."}</li>
                  <li>{zh ? "首次打开在「系统设置 → 隐私与安全性」里点「仍要打开」。" : "Allow first launch in System Settings → Privacy & Security → Open Anyway."}</li>
                  <li>{zh ? "按新手向导开启辅助功能与屏幕录制权限即可完整使用。" : "Complete the guided onboarding checklist for Accessibility & Screen Recording."}</li>
                </ol>
              )}
              <a
                href={RELEASE_URLS.macos}
                target="_blank"
                rel="noreferrer"
                className="btn btn-outline"
                onClick={() => sfx.approve()}
              >
                <Download size={15} />
                <span>{zh ? "前往 Releases 下载 DMG" : "Download macOS DMG"}</span>
              </a>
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
        <div className="container kf-inner">
          <div className="kf-brand">
            <FuyuAppIcon size={22} />
            <span>{zh ? "浮屿 Fuyu · AGPL-3.0 开源" : "Fuyu · AGPL-3.0 Open Source"}</span>
          </div>

          <div className="kf-links">
            <a href={RELEASE_URLS.github} target="_blank" rel="noreferrer">GitHub <ArrowUpRight size={12} /></a>
            <a href={RELEASE_URLS.plugins} target="_blank" rel="noreferrer">{zh ? "插件市场" : "Plugin Market"}</a>
            <a href={RELEASE_URLS.cordis} target="_blank" rel="noreferrer">tauri-cordis</a>
            <a href={RELEASE_URLS.discord} target="_blank" rel="noreferrer">Discord</a>
            <a href={RELEASE_URLS.issues} target="_blank" rel="noreferrer">{zh ? "反馈问题" : "Issues"}</a>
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
      </footer>
    </>
  );
}
