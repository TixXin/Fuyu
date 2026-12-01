import type { MouseEvent } from "react";
import {
  Camera,
  Mic,
  CalendarDays,
  CloudCog,
  Palette,
  Gauge,
  ScanText,
  Video,
  Pin,
  Lock,
} from "lucide-react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import { JELLY_STYLE_LIST, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface CapabilitiesBentoProps {
  lang: Lang;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
}

function handleSpotlight(e: MouseEvent<HTMLDivElement>) {
  const rect = e.currentTarget.getBoundingClientRect();
  e.currentTarget.style.setProperty("--mx", `${e.clientX - rect.left}px`);
  e.currentTarget.style.setProperty("--my", `${e.clientY - rect.top}px`);
}

export function CapabilitiesBento({
  lang,
  liveMood,
  jellyStyle,
  onChangeJellyStyle,
}: CapabilitiesBentoProps) {
  const zh = lang === "zh";

  return (
    <section id="capabilities" className="section">
      <div className="container">
        <div className="section-header">
          <div className="hud-tag">
            <span className="hud-tag-dot" />
            <span>FIG 03 // ORBITAL CAPABILITIES</span>
          </div>
          <h2 className="section-title">
            {zh ? "轻如微尘，全能如指挥舱" : "Featherweight Footprint. Full Command Deck."}
          </h2>
          <p className="section-sub">
            {zh
              ? "把平时需要七八个常驻软件才能搞定的高频工具，融进一座仅占 16 MB 内存的 Rust 原生岛屿。"
              : "Replace a fleet of heavy background utilities with one Rust-powered orbital island consuming just 16 MB at idle."}
          </p>
        </div>

        <div className="bento-grid">
          <div className="bento-card bento-span-2 bento-capture-card glass-panel" onMouseMove={handleSpotlight}>
            <div>
              <div className="bento-head">
                <span className="bento-icon"><Camera size={18} /></span>
                <span className="mono bento-code">CAPTURE // 09</span>
              </div>
              <h3>{zh ? "截图、录屏、OCR 与屏幕贴图" : "Screenshot, MP4/GIF Record, OCR & Pin"}</h3>
              <p>
                {zh
                  ? "区域 / 整窗透明阴影 / 长截图 / 延时截图一气呵成。框选后直接标注、离线 OCR 识字、大模型翻译，或一键钉在桌面上对照参考；同步支持流畅 MP4 与 GIF 录屏。"
                  : "Region, transparent-shadow window, scrolling & delayed captures. Annotate, run OCR, translate on the spot, pin directly to screen, or record crisp MP4 & GIF clips."}
              </p>
              <div className="bento-tag-row mono">
                <span><ScanText size={12} /> {zh ? "本地 OCR" : "Instant OCR"}</span>
                <span><Pin size={12} /> {zh ? "透明阴影贴图" : "Window Pin"}</span>
                <span><Video size={12} /> MP4 / GIF</span>
              </div>
            </div>

            <div className="bento-micro-pin" aria-hidden="true">
              <div className="micro-pin-bar mono">
                <span>PIN · 1280×720</span>
                <b>OCR 99.4%</b>
              </div>
              <div className="micro-pin-body mono">
                <span className="micro-scan-beam" />
                <code>SELECT * FROM islands</code>
                <code>WHERE ram_mb &lt;= 16;</code>
              </div>
            </div>
          </div>

          <div className="bento-card glass-panel" onMouseMove={handleSpotlight}>
            <div className="bento-head">
              <span className="bento-icon bento-icon-mint"><Gauge size={18} /></span>
              <span className="mono bento-code">BENCHMARK</span>
            </div>
            <h3>{zh ? "16 MB 原生轻盈" : "16 MB Rust Native"}</h3>
            <p>
              {zh
                ? "基于 Tauri 2 与系统原生 WebView 构建，收起闲置时本体仅约 16 MB，Agent 列表每秒刷新仅占单核 0.1%。"
                : "Built on Tauri 2 & Rust. Idle memory sits around 16 MB with 0.1% single-core agent refresh."}
            </p>
            <div className="bench-bars mono">
              <div className="bench-row">
                <span>Fuyu</span>
                <div className="bench-track"><i className="bench-fuyu" style={{ width: "10%" }} /></div>
                <b>16 MB</b>
              </div>
              <div className="bench-row">
                <span>Electron</span>
                <div className="bench-track"><i className="bench-other" style={{ width: "92%" }} /></div>
                <b>280 MB</b>
              </div>
            </div>
          </div>

          <div className="bento-card glass-panel" onMouseMove={handleSpotlight}>
            <div className="bento-head">
              <span className="bento-icon"><Mic size={18} /></span>
              <span className="mono bento-code">VOICE // LOCAL</span>
            </div>
            <h3>{zh ? "离线语音速记与计时" : "Offline Voice Input & Timers"}</h3>
            <p>
              {zh
                ? "按下快捷键即刻本地离线语音识别，不上传云端；一句话直接存为待办或追加到每日笔记。"
                : "Hit a hotkey for 100% local speech recognition. Turn thoughts into todos or daily notes instantly."}
            </p>
            <div className="micro-voice-box mono">
              <span className="nav-island-eq"><i /><i /><i /><i /><i /></span>
              <span>{zh ? "“明早十点过一下发版清单” → 已存待办" : '"Review release list at 10am" → Saved'}</span>
            </div>
          </div>

          <div className="bento-card glass-panel" onMouseMove={handleSpotlight}>
            <div className="bento-head">
              <span className="bento-icon"><CalendarDays size={18} /></span>
              <span className="mono bento-code">SCHEDULE</span>
            </div>
            <h3>{zh ? "农历月历与会议倒计时" : "Calendar & Meeting Countdown"}</h3>
            <p>
              {zh
                ? "一眼查看今明日程、农历与法定节假日；会议即将开始时，岛屿自动切换倒计时并一键入会。"
                : "Today & tomorrow agenda with lunar dates and holidays. Meetings morph into a live countdown pill."}
            </p>
            <div className="micro-cal-pill mono">
              <i />
              <span>T-04:18</span>
              <b>{zh ? "302 评审会 · 一键入会" : "Review · Join"}</b>
            </div>
          </div>

          <div className="bento-card glass-panel" onMouseMove={handleSpotlight}>
            <div className="bento-head">
              <span className="bento-icon bento-icon-mint"><CloudCog size={18} /></span>
              <span className="mono bento-code">E2EE SYNC</span>
            </div>
            <h3>{zh ? "端到端加密跨设备同步" : "Encrypted Multi-Device Sync"}</h3>
            <p>
              {zh
                ? "通过 WebDAV 或共享文件夹同步待办、笔记与配置，全程端到端加密，不绑定中心化账号。"
                : "Sync settings, todos and notes via WebDAV or shared folders with end-to-end encryption."}
            </p>
            <div className="micro-sync-flow mono">
              <span>macOS</span>
              <b><Lock size={11} /> AES-GCM</b>
              <span>Win 11</span>
            </div>
          </div>

          <div className="bento-card bento-span-3 glass-panel bento-theme-card" onMouseMove={handleSpotlight}>
            <div className="bento-theme-left">
              <div className="bento-head">
                <span className="bento-icon"><Palette size={18} /></span>
                <span className="mono bento-code">PERSONALIZATION · CLICK TO APPLY</span>
              </div>
              <h3>{zh ? "主题市场 × 七种水母画风（点击即刻切换全站水母）" : "Theme Market × 7 Live Jellyfish Styles (Click to Apply)"}</h3>
              <p>
                {zh
                  ? "支持矢量与六种物理像素对齐的像素水母画风，随主题预设与 macOS 菜单栏同步生效。"
                  : "Vector plus 6 crisp DPI-aligned pixel jellyfish styles that sync with themes and the macOS menu bar."}
              </p>
            </div>
            <div className="bento-jelly-gallery">
              {JELLY_STYLE_LIST.map((st) => (
                <button
                  key={st.id}
                  type="button"
                  className={`jelly-gallery-tile ${jellyStyle === st.id ? "active" : ""}`}
                  onClick={() => {
                    sfx.click();
                    onChangeJellyStyle(st.id);
                  }}
                >
                  <JellyfishAvatar mood={liveMood} styleMode={st.id} size={36} trackCursor={false} />
                  <strong>{zh ? st.labelZh : st.labelEn}</strong>
                  <span className="mono">{st.grid}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
