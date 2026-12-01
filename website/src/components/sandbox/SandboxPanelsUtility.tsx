import { useState, type DragEvent } from "react";
import {
  Search,
  Star,
  Copy,
  Upload,
  Trash2,
  Send,
  Sparkles,
  Volume2,
  Sun,
  KeyRound,
  Camera,
  Mic,
  BatteryCharging,
  Play,
  Pause,
  Clock,
  Clipboard,
  Link2,
  Image as ImageIcon,
  FileText,
} from "lucide-react";
import {
  JELLY_STYLE_LIST,
  TRANSLATION_PRESETS,
  type DemoClipboardItem,
  type DemoMessage,
  type JellyStyle,
  type Lang,
} from "../../data/siteData";
import { sfx } from "../../utils/sfx";

export interface StagedFile {
  id: string;
  name: string;
  size: string;
  kind: string;
}

interface UtilityPanelsProps {
  tab: "clipboard" | "shelf" | "translate" | "messages" | "timer" | "hud";
  lang: Lang;
  clipItems: DemoClipboardItem[];
  copiedId: string | null;
  onCopyClip: (id: string, text: string) => void;
  onToggleStarClip: (id: string) => void;
  stagedFiles: StagedFile[];
  onStageFile: (file: StagedFile) => void;
  onRemoveFile: (id: string) => void;
  translateSrc: string;
  onTranslateSrcChange: (v: string) => void;
  messages: DemoMessage[];
  replyDraft: string;
  onReplyDraftChange: (v: string) => void;
  onSendReply: () => void;
  onSimulatePopup: () => void;
  focusSec: number;
  focusRunning: boolean;
  onToggleFocus: () => void;
  volume: number;
  brightness: number;
  capsLock: boolean;
  micActive: boolean;
  airpodsPct: number;
  onTriggerHud: (kind: "volume" | "brightness" | "caps" | "privacy" | "battery", val?: number) => void;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
}

export function SandboxPanelsUtility(props: UtilityPanelsProps) {
  const { tab, lang } = props;
  const zh = lang === "zh";
  const [clipTab, setClipTab] = useState<"all" | "star" | "image">("all");
  const [clipQuery, setClipQuery] = useState("");
  const [transMode, setTransMode] = useState<"auto" | "zh2en" | "en2zh">("auto");
  const [dragOver, setDragOver] = useState(false);

  if (tab === "clipboard") {
    const list = props.clipItems.filter((item) => {
      if (clipTab === "star" && !item.starred) return false;
      if (clipTab === "image" && item.kind !== "image") return false;
      if (clipQuery.trim()) {
        return item.content.toLowerCase().includes(clipQuery.trim().toLowerCase());
      }
      return true;
    });

    return (
      <div className="real-panel real-clip-panel">
        <div className="real-subbar">
          <div className="real-subtabs">
            <button type="button" className={clipTab === "all" ? "active" : ""} onClick={() => setClipTab("all")}>
              {zh ? "全部" : "All"}
            </button>
            <button type="button" className={clipTab === "star" ? "active" : ""} onClick={() => setClipTab("star")}>
              {zh ? "收藏" : "Starred"}
            </button>
            <button type="button" className={clipTab === "image" ? "active" : ""} onClick={() => setClipTab("image")}>
              {zh ? "图片" : "Images"}
            </button>
          </div>
          <span className="real-clip-total mono">{list.length} ···</span>
        </div>

        <div className="real-clip-search">
          <Search size={13} />
          <input
            type="text"
            value={clipQuery}
            onChange={(e) => setClipQuery(e.target.value)}
            placeholder={zh ? "搜索内容、备注或 #标签" : "Search history, notes or #tags"}
          />
          <kbd className="mono">Ctrl+Shift+V</kbd>
        </div>

        <div className="real-clip-rows">
          {list.map((item) => (
            <div key={item.id} className="real-clip-row" onClick={() => props.onCopyClip(item.id, item.content)}>
              <span className={`real-clip-thumb kind-${item.kind}`}>
                {item.kind === "link" ? (
                  <Link2 size={14} />
                ) : item.kind === "image" ? (
                  <ImageIcon size={14} />
                ) : item.kind === "code" ? (
                  <Clipboard size={14} />
                ) : (
                  <FileText size={14} />
                )}
              </span>
              <div className="real-clip-meta">
                <strong>{item.content}</strong>
                <span>
                  {zh ? `${item.sourceZh} · ${item.timeZh}` : `${item.sourceEn} · ${item.timeEn}`}
                  {props.copiedId === item.id ? (zh ? " · 已复制 ✓" : " · Copied ✓") : ""}
                </span>
              </div>
              <button
                type="button"
                className={`real-star-btn ${item.starred ? "starred" : ""}`}
                onClick={(e) => {
                  e.stopPropagation();
                  props.onToggleStarClip(item.id);
                }}
                aria-label="Star clipboard item"
              >
                <Star size={14} fill={item.starred ? "currentColor" : "none"} />
              </button>
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (tab === "shelf") {
    const handleDrop = (e: DragEvent<HTMLDivElement>) => {
      e.preventDefault();
      setDragOver(false);
      const desktopPayload = e.dataTransfer.getData("application/x-fuyu-file");
      if (desktopPayload) {
        try {
          const parsed = JSON.parse(desktopPayload) as StagedFile;
          props.onStageFile({ ...parsed, id: `drop-${Date.now()}` });
          return;
        } catch {
          return;
        }
      }
      const files = Array.from(e.dataTransfer.files);
      for (const f of files) {
        const ext = f.name.split(".").pop()?.toUpperCase().slice(0, 4) || "FILE";
        const kb = Math.max(1, Math.round(f.size / 1024));
        props.onStageFile({
          id: `os-${Date.now()}-${f.name}`,
          name: f.name,
          size: kb > 1024 ? `${(kb / 1024).toFixed(1)} MB` : `${kb} KB`,
          kind: ext,
        });
      }
    };

    return (
      <div
        className={`real-panel real-shelf-panel ${dragOver ? "drag-over" : ""}`}
        onDragOver={(e) => {
          e.preventDefault();
          setDragOver(true);
        }}
        onDragLeave={() => setDragOver(false)}
        onDrop={handleDrop}
      >
        <div className="real-shelf-zone">
          <Upload size={20} className="real-shelf-ico" />
          <strong>{zh ? "拖入桌面文件或电脑里的任意文件到岛上暂存" : "Drag desktop cards or real OS files directly onto the island"}</strong>
          <span>{zh ? "切换窗口后再拖出到微信、飞书或设计软件" : "Switch apps freely, then drag staged files straight out"}</span>
        </div>

        <div className="real-staged-grid">
          {props.stagedFiles.map((f) => (
            <div key={f.id} className="real-staged-card">
              <span className="real-file-badge mono">{f.kind}</span>
              <div>
                <strong>{f.name}</strong>
                <span className="mono">{f.size}</span>
              </div>
              <button type="button" onClick={() => props.onRemoveFile(f.id)} aria-label="Remove file">
                <Trash2 size={13} />
              </button>
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (tab === "translate") {
    const matched = TRANSLATION_PRESETS.find((p) => p.src === props.translateSrc);
    const hasCjk = /[\u4e00-\u9fff]/.test(props.translateSrc);
    const wantEn = transMode === "zh2en" || (transMode === "auto" && hasCjk);
    const output = !props.translateSrc.trim()
      ? zh ? "译文会显示在这里" : "Translation appears here"
      : matched
        ? wantEn ? matched.en : matched.zh
        : wantEn
          ? `[SiliconFlow · EN] ${props.translateSrc}`
          : `[硅基流动 · 中文] ${props.translateSrc}`;

    return (
      <div className="real-panel real-trans-panel">
        <div className="real-trans-top">
          <div className="real-trans-modes">
            <button type="button" className={transMode === "auto" ? "active" : ""} onClick={() => setTransMode("auto")}>
              {zh ? "自动" : "Auto"}
            </button>
            <button type="button" className={transMode === "zh2en" ? "active" : ""} onClick={() => setTransMode("zh2en")}>
              {zh ? "中 → 英" : "ZH → EN"}
            </button>
            <button type="button" className={transMode === "en2zh" ? "active" : ""} onClick={() => setTransMode("en2zh")}>
              {zh ? "英 → 中" : "EN → ZH"}
            </button>
          </div>
          <span className="real-trans-hint">{zh ? "中文翻成英文，其他翻成中文" : "Auto-detects source language"}</span>
          <span className="real-trans-provider">
            <i /> {zh ? "硅基流动" : "SiliconFlow"}
          </span>
        </div>

        <div className="real-trans-split">
          <div className="real-trans-box">
            <div className="real-trans-label">{zh ? "原文" : "Source"}</div>
            <textarea
              value={props.translateSrc}
              onChange={(e) => props.onTranslateSrcChange(e.target.value)}
              rows={4}
              placeholder={zh ? "输入要翻译的文字，Enter 翻译" : "Type text to translate..."}
            />
            <div className="real-trans-foot">
              <button
                type="button"
                className="real-mini-link"
                onClick={() => props.onTranslateSrcChange(TRANSLATION_PRESETS[1].src)}
              >
                {zh ? "换一句示例" : "Sample"}
              </button>
              <span className="real-enter-pill mono">{zh ? "翻译 Enter" : "Translate ↵"}</span>
            </div>
          </div>

          <div className="real-trans-box real-trans-box-out">
            <div className="real-trans-label accent">{zh ? "译文" : "Translation"}</div>
            <div className="real-trans-text">{output}</div>
            <div className="real-trans-foot">
              <button
                type="button"
                className="real-mini-link"
                onClick={() => {
                  sfx.click();
                  if (navigator.clipboard) void navigator.clipboard.writeText(output).catch(() => {});
                }}
              >
                <Copy size={12} /> {zh ? "复制" : "Copy"}
              </button>
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (tab === "messages") {
    return (
      <div className="real-panel real-msg-panel">
        <div className="real-msg-list">
          {props.messages.map((m) => (
            <div key={m.id} className={`real-msg-item ${m.unread ? "unread" : ""}`}>
              <img src={m.icon} alt={m.app} className="real-brand-img" />
              <div className="real-msg-content">
                <div className="real-msg-head">
                  <strong>{zh ? m.senderZh : m.senderEn}</strong>
                  <span className="mono">{m.time}</span>
                </div>
                <p>{zh ? m.textZh : m.textEn}</p>
              </div>
            </div>
          ))}
        </div>
        <div className="real-msg-actions">
          <form
            className="real-reply-bar"
            onSubmit={(e) => {
              e.preventDefault();
              props.onSendReply();
            }}
          >
            <input
              type="text"
              value={props.replyDraft}
              onChange={(e) => props.onReplyDraftChange(e.target.value)}
              placeholder={zh ? "在岛上直接回复消息或邮件…" : "Reply right from the island..."}
            />
            <button type="submit" aria-label="Send reply">
              <Send size={13} />
            </button>
          </form>
          <button type="button" className="r-btn r-btn-cyan" onClick={props.onSimulatePopup}>
            <Sparkles size={13} /> {zh ? "演示收起态新消息弹窗" : "Simulate Pop-up"}
          </button>
        </div>
      </div>
    );
  }

  if (tab === "timer") {
    const mins = String(Math.floor(props.focusSec / 60)).padStart(2, "0");
    const secs = String(props.focusSec % 60).padStart(2, "0");
    return (
      <div className="real-panel real-timer-panel">
        <div className="real-timer-display">
          <span className="mono panel-kicker"><Clock size={12} /> POMODORO // BREAK GUARD</span>
          <div className="real-timer-digits mono">
            {mins}:{secs}
          </div>
          <button type="button" className="r-btn r-btn-allow" onClick={props.onToggleFocus}>
            {props.focusRunning ? <Pause size={14} /> : <Play size={14} />}
            {props.focusRunning ? (zh ? "暂停专注" : "Pause Focus") : (zh ? "开始 25 分钟深度专注" : "Start 25m Focus")}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="real-panel real-hud-panel">
      <div className="real-hud-sliders">
        <label className="real-hud-slider">
          <span className="mono"><Volume2 size={13} /> {zh ? "系统音量" : "VOLUME"} {props.volume}%</span>
          <input
            type="range"
            min={0}
            max={100}
            value={props.volume}
            onChange={(e) => props.onTriggerHud("volume", Number(e.target.value))}
          />
        </label>
        <label className="real-hud-slider">
          <span className="mono"><Sun size={13} /> {zh ? "屏幕亮度" : "BRIGHTNESS"} {props.brightness}%</span>
          <input
            type="range"
            min={10}
            max={100}
            value={props.brightness}
            onChange={(e) => props.onTriggerHud("brightness", Number(e.target.value))}
          />
        </label>
      </div>

      <div className="real-hud-chips">
        <button type="button" className={`r-chip ${props.capsLock ? "active" : ""}`} onClick={() => props.onTriggerHud("caps")}>
          <KeyRound size={13} /> {zh ? "大写锁定 HUD" : "Caps Lock"}
        </button>
        <button type="button" className={`r-chip ${props.micActive ? "active" : ""}`} onClick={() => props.onTriggerHud("privacy")}>
          <Camera size={13} /> <Mic size={13} /> {zh ? "摄像头 / 麦克风占用" : "Privacy Sensor"}
        </button>
        <button type="button" className="r-chip" onClick={() => props.onTriggerHud("battery")}>
          <BatteryCharging size={13} /> AirPods Pro · {props.airpodsPct}%
        </button>
      </div>

      <div className="real-style-picker">
        <span className="mono">{zh ? "水母画风（全站同步）" : "JELLYFISH STYLE"}</span>
        <div className="real-style-row">
          {JELLY_STYLE_LIST.map((st) => (
            <button
              key={st.id}
              type="button"
              className={props.jellyStyle === st.id ? "active" : ""}
              onClick={() => {
                sfx.click();
                props.onChangeJellyStyle(st.id);
              }}
            >
              {zh ? st.labelZh : st.labelEn}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
