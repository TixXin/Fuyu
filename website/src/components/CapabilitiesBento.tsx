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
import type { Lang } from "../data/siteData";

interface CapabilitiesBentoProps {
  lang: Lang;
}

function handleSpotlight(e: MouseEvent<HTMLDivElement>) {
  const rect = e.currentTarget.getBoundingClientRect();
  e.currentTarget.style.setProperty("--mx", `${e.clientX - rect.left}px`);
  e.currentTarget.style.setProperty("--my", `${e.clientY - rect.top}px`);
}

export function CapabilitiesBento({ lang }: CapabilitiesBentoProps) {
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
          <div className="bento-card bento-span-2 glass-panel" onMouseMove={handleSpotlight}>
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
                ? "按下快捷键即刻本地离线语音识别，不上传云端；一句话直接存为待办或追加到每日笔记，配合番茄专注与护眼久坐提醒。"
                : "Hit a hotkey for 100% local speech recognition. Turn fleeting thoughts into todos or daily notes alongside timers & break reminders."}
            </p>
          </div>

          <div className="bento-card glass-panel" onMouseMove={handleSpotlight}>
            <div className="bento-head">
              <span className="bento-icon"><CalendarDays size={18} /></span>
              <span className="mono bento-code">SCHEDULE</span>
            </div>
            <h3>{zh ? "农历月历与会议倒计时" : "Calendar & Meeting Countdown"}</h3>
            <p>
              {zh
                ? "一眼查看今明日程、农历与法定节假日；会议即将开始时，岛屿自动切换倒计时胶囊并支持一键入会。"
                : "Today & tomorrow agenda with lunar dates and holidays. Upcoming meetings morph into a live countdown with one-click join."}
            </p>
          </div>

          <div className="bento-card glass-panel" onMouseMove={handleSpotlight}>
            <div className="bento-head">
              <span className="bento-icon bento-icon-mint"><CloudCog size={18} /></span>
              <span className="mono bento-code">E2EE SYNC</span>
            </div>
            <h3>{zh ? "端到端加密跨设备同步" : "Encrypted Multi-Device Sync"}</h3>
            <p>
              {zh
                ? "通过 WebDAV 或共享文件夹同步待办、笔记与配置，全程端到端加密。不绑定任何中心化云账号。"
                : "Sync settings, todos and notes via WebDAV or shared folders with end-to-end encryption — zero cloud lock-in."}
            </p>
            <div className="bento-tag-row mono">
              <span><Lock size={12} /> WebDAV · Local E2EE</span>
            </div>
          </div>

          <div className="bento-card bento-span-3 glass-panel bento-theme-card" onMouseMove={handleSpotlight}>
            <div className="bento-theme-left">
              <div className="bento-head">
                <span className="bento-icon"><Palette size={18} /></span>
                <span className="mono bento-code">PERSONALIZATION</span>
              </div>
              <h3>{zh ? "主题市场 × 六种像素水母 × 物理像素对齐" : "Theme Market × 6 Pixel Jellyfish Styles"}</h3>
              <p>
                {zh
                  ? "从极简玻璃态、深海荧光到像素霓虹，支持自由定制外观预设、收起手感与 6 种像素水母画风（扁平 / 描边 / 单色 / 霓虹 / 大颗粒 / 精细），并按屏幕 DPI 整像素锐利渲染。"
                  : "Pick curated appearances from the Theme Market, tune spring feel, or switch between vector and 6 crisp pixel-aligned jellyfish styles that sync all the way to the macOS menu bar."}
              </p>
            </div>
            <div className="bento-style-chips mono">
              <span>vector</span>
              <span>flat · 17×12</span>
              <span>sticker</span>
              <span>mono</span>
              <span>neon</span>
              <span>chunky · 11×8</span>
              <span>fine · 33×24</span>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
