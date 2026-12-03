import { Camera, Mic, CalendarDays, CloudCog, Lock } from "lucide-react";
import type { Lang } from "../data/siteData";

interface CapabilitiesBentoProps {
  lang: Lang;
}

export function CapabilitiesBento({ lang }: CapabilitiesBentoProps) {
  const zh = lang === "zh";

  return (
    <section id="capabilities" className="chapter">
      <div className="container">
        <div className="perf-hero-split">
          <div className="perf-stat-anchor">
            <span className="chapter-eyebrow">{zh ? "Rust & Tauri 2 原生底座" : "Rust & Tauri 2 Native"}</span>
            <div className="perf-giant-num mono">
              16<span>MB</span>
            </div>
            <p className="perf-giant-sub">
              {zh
                ? "收起闲置时，浮屿本体内存仅约 16 MB；AI Agent 列表每秒刷新仅占单核 0.1%。"
                : "Around 16 MB idle memory at rest, with 0.1% single-core CPU for live agent updates."}
            </p>
          </div>

          <div className="perf-bars-panel">
            <div className="perf-bar-item">
              <div className="perf-bar-head">
                <strong>{zh ? "浮屿 Fuyu（Tauri 2 + Rust）" : "Fuyu (Tauri 2 + Rust)"}</strong>
                <span className="mono">16 MB</span>
              </div>
              <div className="perf-track">
                <i className="perf-fill-fuyu" style={{ width: "8%" }} />
              </div>
            </div>

            <div className="perf-bar-item">
              <div className="perf-bar-head dim">
                <span>{zh ? "常见 Electron 桌面效率工具" : "Typical Electron desktop apps"}</span>
                <span className="mono">280+ MB</span>
              </div>
              <div className="perf-track">
                <i className="perf-fill-other" style={{ width: "92%" }} />
              </div>
            </div>

            <div className="perf-mini-facts">
              <div>
                <strong className="mono">0.1%</strong>
                <span>{zh ? "Agent 每秒刷新占核" : "Agent poll CPU"}</span>
              </div>
              <div>
                <strong className="mono">100%</strong>
                <span>{zh ? "默认本机存储" : "Local-first data"}</span>
              </div>
              <div>
                <strong className="mono">DPI</strong>
                <span>{zh ? "像素水母整像素对齐" : "Pixel-perfect DPI"}</span>
              </div>
            </div>
          </div>
        </div>

        <div className="arch-2x2-grid">
          <div className="arch-cell">
            <div className="arch-cell-ico"><Camera size={18} /></div>
            <h3>{zh ? "截图、录屏、OCR 与屏幕贴图" : "Screenshot, Record, OCR & Pin"}</h3>
            <p>
              {zh
                ? "区域、整窗透明阴影、长截图与延时截图一气呵成。框选后直接标注、本地 OCR 识字、翻译或钉在桌面，同步支持 MP4 与 GIF 录屏。"
                : "Region, transparent-shadow window, scrolling & delayed captures with instant OCR, annotations, screen pinning, and MP4 / GIF recording."}
            </p>
            <div className="arch-micro-visual mono">
              <span>PIN · 1280×720</span>
              <em>OCR 99.4%</em>
            </div>
          </div>

          <div className="arch-cell">
            <div className="arch-cell-ico"><Mic size={18} /></div>
            <h3>{zh ? "离线语音速记与专注计时" : "Offline Voice Input & Focus"}</h3>
            <p>
              {zh
                ? "按下快捷键纯本地离线识别，不上传云端。一句话直接存为待办或追加进每日笔记，配合番茄专注与护眼久坐提醒。"
                : "100% local speech recognition at a hotkey — turn spoken thoughts straight into todos or daily notes with built-in timers."}
            </p>
            <div className="arch-micro-visual mono">
              <span className="nav-island-eq"><i /><i /><i /><i /><i /></span>
              <span>{zh ? "“明早十点过发版清单” → 已存待办" : '"Review release list at 10am" → Saved'}</span>
            </div>
          </div>

          <div className="arch-cell">
            <div className="arch-cell-ico"><CalendarDays size={18} /></div>
            <h3>{zh ? "农历月历与会议倒计时" : "Calendar & Meeting Countdown"}</h3>
            <p>
              {zh
                ? "今明日程、农历与法定节假日一目了然。会议临近时，顶部小岛自动切出倒计时胶囊，点一下即可入会。"
                : "Today & tomorrow agenda with lunar dates and holidays. Meetings surface as a calm countdown pill with one-click join."}
            </p>
            <div className="arch-micro-visual mono">
              <span className="dot-mint" />
              <span>T-04:18 · {zh ? "302 评审会" : "Design Review"}</span>
              <em>{zh ? "一键入会" : "Join"}</em>
            </div>
          </div>

          <div className="arch-cell">
            <div className="arch-cell-ico"><CloudCog size={18} /></div>
            <h3>{zh ? "端到端加密跨设备同步" : "End-to-End Encrypted Sync"}</h3>
            <p>
              {zh
                ? "通过 WebDAV 或共享文件夹同步多台电脑上的待办、笔记、主题与配置，全程端到端加密，不绑定中心化账号。"
                : "Keep todos, notes, themes and settings synced across devices over WebDAV or shared folders with full E2EE."}
            </p>
            <div className="arch-micro-visual mono">
              <span>macOS</span>
              <em><Lock size={11} /> AES-GCM</em>
              <span>Windows 11</span>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
