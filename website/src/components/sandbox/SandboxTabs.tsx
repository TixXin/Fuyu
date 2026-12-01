import {
  Check,
  X,
  Plus,
  Play,
  Pause,
  SkipBack,
  SkipForward,
  Send,
  Copy,
  Upload,
  Trash2,
  Languages,
  Volume2,
  Sun,
  Camera,
  Mic,
  BatteryCharging,
  KeyRound,
  Terminal,
  Smartphone,
  Sparkles,
  Clock,
  Pin,
} from "lucide-react";
import {
  DEMO_CLIPBOARD,
  DEMO_TRACKS,
  TRANSLATION_PRESETS,
  type DemoMessage,
  type JellyMood,
  type Lang,
} from "../../data/siteData";
import { sfx } from "../../utils/sfx";

export type SandboxTabId =
  | "agent"
  | "todo"
  | "music"
  | "messages"
  | "clipboard"
  | "translate"
  | "hud";

export interface TodoItem {
  id: string;
  title: string;
  done: boolean;
  pinned: boolean;
}

export interface StagedFile {
  id: string;
  name: string;
  size: string;
  kind: string;
}

export interface AgentApproval {
  id: string;
  agent: string;
  host: string;
  command: string;
  state: "pending" | "approved" | "denied";
}

interface SandboxTabsProps {
  tab: SandboxTabId;
  lang: Lang;
  approval: AgentApproval;
  onDecideApproval: (decision: "approved" | "denied") => void;
  onSpawnApproval: () => void;
  onPushPhone: () => void;
  phonePushed: boolean;
  todos: TodoItem[];
  newTodo: string;
  onNewTodoChange: (v: string) => void;
  onAddTodo: () => void;
  onToggleTodo: (id: string) => void;
  onPinTodo: (id: string) => void;
  focusSec: number;
  focusRunning: boolean;
  onToggleFocus: () => void;
  trackIdx: number;
  playing: boolean;
  progress: number;
  lyricIdx: number;
  onTogglePlay: () => void;
  onStepTrack: (delta: number) => void;
  onSeek: (pct: number) => void;
  messages: DemoMessage[];
  replyDraft: string;
  onReplyDraftChange: (v: string) => void;
  onSendReply: () => void;
  onSimulateIncoming: () => void;
  copiedId: string | null;
  onCopyClip: (id: string, text: string) => void;
  stagedFiles: StagedFile[];
  onStageSampleFile: (file: StagedFile) => void;
  onRemoveFile: (id: string) => void;
  translateSrc: string;
  translateTarget: "zh" | "en" | "ja" | "ko";
  onTranslateSrcChange: (v: string) => void;
  onTranslateTargetChange: (t: "zh" | "en" | "ja" | "ko") => void;
  volume: number;
  brightness: number;
  capsLock: boolean;
  micActive: boolean;
  airpodsPct: number;
  onTriggerHud: (kind: "volume" | "brightness" | "caps" | "privacy" | "battery", val?: number) => void;
  onMoodHint: (mood: JellyMood) => void;
}

const SAMPLE_DROPPABLE: StagedFile[] = [
  { id: "f-a", name: "fuyu-v3-spec.fig", size: "14.2 MB", kind: "FIG" },
  { id: "f-b", name: "orbit-demo.mp4", size: "8.6 MB", kind: "MP4" },
  { id: "f-c", name: "weather.fuyu", size: "312 KB", kind: "PKG" },
];

export function SandboxTabs(props: SandboxTabsProps) {
  const { tab, lang } = props;
  const zh = lang === "zh";

  if (tab === "agent") {
    const { approval } = props;
    return (
      <div className="sb-panel sb-agent-panel">
        <div className="sb-agent-card">
          <div className="sb-agent-head">
            <span className="sb-agent-badge mono">
              <Terminal size={12} /> {approval.agent}
            </span>
            <span className="sb-host-chip mono">{approval.host}</span>
            <span className={`sb-status-chip sb-status-${approval.state} mono`}>
              {approval.state === "pending"
                ? zh ? "等待批准" : "AWAITING"
                : approval.state === "approved"
                  ? zh ? "已放行" : "APPROVED"
                  : zh ? "已拒绝" : "DENIED"}
            </span>
          </div>

          <div className="sb-cmd-box mono">
            <span className="sb-cmd-prompt">$</span>
            <code>{approval.command}</code>
          </div>

          <div className="sb-agent-actions">
            {approval.state === "pending" ? (
              <>
                <button
                  type="button"
                  className="sb-act-btn sb-act-deny"
                  onClick={() => props.onDecideApproval("denied")}
                >
                  <X size={14} /> {zh ? "拒绝执行" : "Deny"}
                </button>
                <button
                  type="button"
                  className="sb-act-btn sb-act-allow"
                  onClick={() => props.onDecideApproval("approved")}
                >
                  <Check size={14} /> {zh ? "允许并放行" : "Approve"}
                </button>
              </>
            ) : (
              <button
                type="button"
                className="sb-act-btn sb-act-spawn"
                onClick={props.onSpawnApproval}
              >
                <Sparkles size={14} /> {zh ? "模拟下一条 Agent 审批请求" : "Trigger Next Agent Approval"}
              </button>
            )}
            <button
              type="button"
              className={`sb-act-btn sb-act-ghost ${props.phonePushed ? "active" : ""}`}
              onClick={props.onPushPhone}
            >
              <Smartphone size={13} />
              {props.phonePushed
                ? zh ? "已推送至手机" : "Pushed to Phone"
                : zh ? "推送到 Telegram / Bark" : "Push to Mobile"}
            </button>
          </div>
        </div>

        <div className="sb-agent-side">
          <div className="sb-quota-box">
            <div className="sb-quota-ring">
              <svg viewBox="0 0 64 64" width="54" height="54">
                <circle cx="32" cy="32" r="25" fill="none" stroke="rgba(255,255,255,0.08)" strokeWidth="5" />
                <circle
                  cx="32"
                  cy="32"
                  r="25"
                  fill="none"
                  stroke="#00FFC8"
                  strokeWidth="5"
                  strokeDasharray="157"
                  strokeDashoffset="44"
                  strokeLinecap="round"
                  transform="rotate(-90 32 32)"
                />
              </svg>
              <span className="mono">72%</span>
            </div>
            <div>
              <div className="sb-side-title">{zh ? "5 小时额度环" : "Session Quota"}</div>
              <div className="sb-side-sub mono">Claude · Codex · Cursor</div>
            </div>
          </div>
          <div className="sb-mini-sessions mono">
            <div className="sb-sess-row">
              <i style={{ background: "#6DB6F4" }} />
              <span>claude-code · main</span>
              <b>RUN</b>
            </div>
            <div className="sb-sess-row">
              <i style={{ background: "#5ED69E" }} />
              <span>codex · ssh://gpu-02</span>
              <b>OK</b>
            </div>
            <div className="sb-sess-row">
              <i style={{ background: "#FFCD3C" }} />
              <span>antigravity · ui</span>
              <b>WAIT</b>
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (tab === "todo") {
    const mins = String(Math.floor(props.focusSec / 60)).padStart(2, "0");
    const secs = String(props.focusSec % 60).padStart(2, "0");
    return (
      <div className="sb-panel sb-todo-panel">
        <div className="sb-todo-main">
          <form
            className="sb-todo-input-row"
            onSubmit={(e) => {
              e.preventDefault();
              props.onAddTodo();
            }}
          >
            <input
              type="text"
              value={props.newTodo}
              onChange={(e) => props.onNewTodoChange(e.target.value)}
              placeholder={zh ? "输入一条新待办并回车，同步到顶部岛屿…" : "Add a task and hit Enter..."}
            />
            <button type="submit" aria-label="Add Todo">
              <Plus size={15} />
            </button>
          </form>
          <div className="sb-todo-list">
            {props.todos.map((item) => (
              <div key={item.id} className={`sb-todo-row ${item.done ? "done" : ""} ${item.pinned ? "pinned" : ""}`}>
                <button
                  type="button"
                  className="sb-todo-check"
                  onClick={() => props.onToggleTodo(item.id)}
                  aria-label="Toggle task"
                >
                  {item.done && <Check size={11} />}
                </button>
                <span className="sb-todo-title">{item.title}</span>
                <button
                  type="button"
                  className={`sb-pin-btn ${item.pinned ? "active" : ""}`}
                  onClick={() => props.onPinTodo(item.id)}
                  title={zh ? "设为当前专注（显示在收起条）" : "Pin as active focus"}
                >
                  <Pin size={12} />
                </button>
              </div>
            ))}
          </div>
        </div>
        <div className="sb-focus-card">
          <div className="sb-focus-head mono">
            <Clock size={13} /> {zh ? "深度专注计时" : "FOCUS TIMER"}
          </div>
          <div className="sb-focus-clock mono">
            {mins}:{secs}
          </div>
          <button type="button" className="sb-act-btn sb-act-allow" onClick={props.onToggleFocus}>
            {props.focusRunning ? <Pause size={13} /> : <Play size={13} />}
            {props.focusRunning ? (zh ? "暂停专注" : "Pause") : (zh ? "开始番茄钟" : "Start Focus")}
          </button>
        </div>
      </div>
    );
  }

  if (tab === "music") {
    const track = DEMO_TRACKS[props.trackIdx];
    const curSec = Math.floor((props.progress / 100) * track.durationSec);
    const fmt = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
    return (
      <div className="sb-panel sb-music-panel">
        <div
          className="sb-album-disc"
          style={{
            background: `radial-gradient(circle at 30% 30%, ${track.accent}, #081427 72%)`,
            boxShadow: `0 0 34px ${track.accent}55`,
          }}
        >
          <div className={`sb-vinyl ${props.playing ? "spinning" : ""}`}>
            <span className="sb-vinyl-core" />
          </div>
        </div>

        <div className="sb-music-info">
          <div className="sb-music-top">
            <div>
              <div className="sb-track-title">{track.title}</div>
              <div className="sb-track-sub mono">
                {track.artist} · {track.album}
              </div>
            </div>
            <div className={`sb-eq-bars ${props.playing ? "active" : ""}`} aria-hidden="true">
              {Array.from({ length: 12 }).map((_, i) => (
                <i key={i} style={{ animationDelay: `${(i % 5) * 0.12}s`, background: track.accent }} />
              ))}
            </div>
          </div>

          <div className="sb-lyrics-line">
            <span className="sb-lyrics-prev">{track.lyrics[(props.lyricIdx + track.lyrics.length - 1) % track.lyrics.length]}</span>
            <strong className="sb-lyrics-curr">{track.lyrics[props.lyricIdx % track.lyrics.length]}</strong>
          </div>

          <div className="sb-music-controls">
            <span className="mono">{fmt(curSec)}</span>
            <input
              type="range"
              min={0}
              max={100}
              value={Math.round(props.progress)}
              onChange={(e) => props.onSeek(Number(e.target.value))}
              className="sb-range"
              aria-label="Track progress"
            />
            <span className="mono">{fmt(track.durationSec)}</span>
            <div className="sb-transport">
              <button type="button" onClick={() => props.onStepTrack(-1)} aria-label="Previous">
                <SkipBack size={14} />
              </button>
              <button type="button" className="sb-play-btn" onClick={props.onTogglePlay} aria-label="Play or Pause">
                {props.playing ? <Pause size={15} /> : <Play size={15} />}
              </button>
              <button type="button" onClick={() => props.onStepTrack(1)} aria-label="Next">
                <SkipForward size={14} />
              </button>
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (tab === "messages") {
    return (
      <div className="sb-panel sb-msg-panel">
        <div className="sb-msg-list">
          {props.messages.map((m) => (
            <div key={m.id} className={`sb-msg-row ${m.unread ? "unread" : ""}`}>
              <span className="sb-msg-app mono" style={{ borderColor: `${m.color}66`, color: m.color }}>
                {zh ? m.appZh : m.app}
              </span>
              <div className="sb-msg-body">
                <div className="sb-msg-meta">
                  <strong>{m.sender}</strong>
                  <span className="mono">{m.time}</span>
                </div>
                <p>{zh ? m.textZh : m.textEn}</p>
              </div>
            </div>
          ))}
        </div>
        <div className="sb-msg-footer">
          <form
            className="sb-reply-form"
            onSubmit={(e) => {
              e.preventDefault();
              props.onSendReply();
            }}
          >
            <input
              type="text"
              value={props.replyDraft}
              onChange={(e) => props.onReplyDraftChange(e.target.value)}
              placeholder={zh ? "在岛上直接回复邮件或消息…" : "Quick reply directly from the island..."}
            />
            <button type="submit" aria-label="Send reply">
              <Send size={13} />
            </button>
          </form>
          <button type="button" className="sb-act-btn sb-act-spawn" onClick={props.onSimulateIncoming}>
            <Sparkles size={13} /> {zh ? "弹出新消息提醒" : "Simulate Pop-up"}
          </button>
        </div>
      </div>
    );
  }

  if (tab === "clipboard") {
    return (
      <div className="sb-panel sb-clip-panel">
        <div className="sb-clip-list">
          {DEMO_CLIPBOARD.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`sb-clip-card ${props.copiedId === item.id ? "copied" : ""}`}
              onClick={() => props.onCopyClip(item.id, item.content)}
            >
              <div className="sb-clip-head mono">
                <span>{item.source}</span>
                <span>{props.copiedId === item.id ? (zh ? "已复制 ✓" : "Copied ✓") : item.time}</span>
              </div>
              <div className="sb-clip-content mono">
                {item.preview && <i className="sb-swatch" style={{ background: item.preview }} />}
                <span>{item.content}</span>
                <Copy size={12} className="sb-clip-icon" />
              </div>
            </button>
          ))}
        </div>
        <div className="sb-shelf-box">
          <div className="sb-shelf-head mono">
            <Upload size={13} /> {zh ? "文件中转站（点击暂存）" : "FILE SHELF (CLICK TO STAGE)"}
          </div>
          <div className="sb-shelf-staged">
            {props.stagedFiles.length === 0 ? (
              <span className="sb-shelf-empty">{zh ? "点击下方样本文件拖入小岛暂存" : "Click a sample file below to stage it"}</span>
            ) : (
              props.stagedFiles.map((f) => (
                <div key={f.id} className="sb-staged-pill">
                  <span className="sb-file-tag mono">{f.kind}</span>
                  <span>{f.name}</span>
                  <button type="button" onClick={() => props.onRemoveFile(f.id)} aria-label="Remove staged file">
                    <Trash2 size={11} />
                  </button>
                </div>
              ))
            )}
          </div>
          <div className="sb-shelf-samples">
            {SAMPLE_DROPPABLE.map((f) => (
              <button
                key={f.id}
                type="button"
                className="sb-sample-btn mono"
                onClick={() => props.onStageSampleFile(f)}
              >
                + {f.name}
              </button>
            ))}
          </div>
        </div>
      </div>
    );
  }

  if (tab === "translate") {
    const matched = TRANSLATION_PRESETS.find((p) => p.src === props.translateSrc);
    const translated = matched
      ? matched[props.translateTarget]
      : props.translateTarget === "zh"
        ? `【AI 极速译文】${props.translateSrc || "请在左侧输入文本"}`
        : props.translateTarget === "ja"
          ? `【AI翻訳】${props.translateSrc || "テキストを入力してください"}`
          : props.translateTarget === "ko"
            ? `【AI 번역】${props.translateSrc || "텍스트를 입력하세요"}`
            : `[Neural Translation] ${props.translateSrc || "Type text on the left"}`;

    return (
      <div className="sb-panel sb-trans-panel">
        <div className="sb-trans-col">
          <div className="sb-trans-bar mono">
            <span><Languages size={12} /> {zh ? "原文 · 自动识别" : "AUTO DETECT"}</span>
            <div className="sb-preset-pills">
              {TRANSLATION_PRESETS.map((p, idx) => (
                <button
                  key={idx}
                  type="button"
                  className={props.translateSrc === p.src ? "active" : ""}
                  onClick={() => {
                    sfx.click();
                    props.onTranslateSrcChange(p.src);
                  }}
                >
                  #{idx + 1}
                </button>
              ))}
            </div>
          </div>
          <textarea
            value={props.translateSrc}
            onChange={(e) => props.onTranslateSrcChange(e.target.value)}
            rows={3}
          />
        </div>

        <div className="sb-trans-col sb-trans-out">
          <div className="sb-trans-bar mono">
            <span>LLM // STREAM</span>
            <div className="sb-preset-pills">
              {(["zh", "en", "ja", "ko"] as const).map((code) => (
                <button
                  key={code}
                  type="button"
                  className={props.translateTarget === code ? "active" : ""}
                  onClick={() => {
                    sfx.click();
                    props.onTranslateTargetChange(code);
                  }}
                >
                  {code.toUpperCase()}
                </button>
              ))}
            </div>
          </div>
          <div className="sb-trans-result">{translated}</div>
        </div>
      </div>
    );
  }

  return (
    <div className="sb-panel sb-hud-panel">
      <div className="sb-hud-sliders">
        <label className="sb-hud-slider">
          <span className="mono"><Volume2 size={14} /> {zh ? "系统音量" : "VOLUME"} ({props.volume}%)</span>
          <input
            type="range"
            min={0}
            max={100}
            value={props.volume}
            onChange={(e) => props.onTriggerHud("volume", Number(e.target.value))}
          />
        </label>
        <label className="sb-hud-slider">
          <span className="mono"><Sun size={14} /> {zh ? "屏幕亮度" : "BRIGHTNESS"} ({props.brightness}%)</span>
          <input
            type="range"
            min={10}
            max={100}
            value={props.brightness}
            onChange={(e) => props.onTriggerHud("brightness", Number(e.target.value))}
          />
        </label>
      </div>
      <div className="sb-hud-toggles">
        <button
          type="button"
          className={`sb-hud-chip ${props.capsLock ? "active" : ""}`}
          onClick={() => props.onTriggerHud("caps")}
        >
          <KeyRound size={14} />
          <span>{zh ? "大写锁定提示" : "Caps Lock HUD"}</span>
        </button>
        <button
          type="button"
          className={`sb-hud-chip ${props.micActive ? "active" : ""}`}
          onClick={() => props.onTriggerHud("privacy")}
        >
          <Camera size={14} />
          <Mic size={14} />
          <span>{zh ? "摄像头 / 麦克风占用" : "Cam & Mic Privacy"}</span>
        </button>
        <button
          type="button"
          className="sb-hud-chip"
          onClick={() => props.onTriggerHud("battery")}
        >
          <BatteryCharging size={14} />
          <span>AirPods Pro · {props.airpodsPct}%</span>
        </button>
      </div>
    </div>
  );
}
