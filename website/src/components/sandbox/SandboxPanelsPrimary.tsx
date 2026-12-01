import { useState } from "react";
import {
  Check,
  X,
  Play,
  Pause,
  SkipBack,
  SkipForward,
  Terminal,
  Smartphone,
  Sparkles,
  Calendar as CalendarIcon,
  Pin,
  ChevronDown,
  Video,
  Trash2,
} from "lucide-react";
import { BRAND_ICONS, DEMO_TRACKS, type Lang } from "../../data/siteData";
import { sfx } from "../../utils/sfx";

export interface TodoItem {
  id: string;
  titleZh: string;
  titleEn: string;
  customTitle?: string;
  done: boolean;
  pinned: boolean;
  temp?: boolean;
}

export interface AgentApproval {
  id: string;
  agent: string;
  icon: string;
  host: string;
  command: string;
  state: "pending" | "approved" | "denied";
}

interface PrimaryPanelsProps {
  tab: "agent" | "todo" | "music" | "calendar";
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
  dailyNote: string;
  onDailyNoteChange: (v: string) => void;
  trackIdx: number;
  playing: boolean;
  progress: number;
  lyricIdx: number;
  onTogglePlay: () => void;
  onStepTrack: (delta: number) => void;
  onSeek: (pct: number) => void;
  onJoinMeeting: () => void;
}

export function SandboxPanelsPrimary(props: PrimaryPanelsProps) {
  const { tab, lang } = props;
  const zh = lang === "zh";
  const [todoView, setTodoView] = useState<"today" | "notes" | "archive">("today");
  const [todoFilter, setTodoFilter] = useState<"all" | "temp">("all");
  const [showDone, setShowDone] = useState(false);

  if (tab === "agent") {
    const { approval } = props;
    const sessions = [
      {
        id: "s1",
        dot: "#5ED69E",
        title: zh ? "fuyu · 给剪贴板加搜索" : "fuyu · add clipboard search",
        tool: "Edit clipboard/search.ts",
        model: "Opus 4.5 · High",
        meta: zh ? "1 个子 Agent · 刚刚" : "1 subagent · just now",
        icon: BRAND_ICONS.claude,
      },
      {
        id: "s2",
        dot: "#6DB6F4",
        title: zh ? "fuyu-site · 整理发布说明" : "fuyu-site · release notes",
        tool: "Run pnpm test:changed",
        model: "Codex · ssh://gpu-02",
        meta: zh ? "6 分" : "6m",
        icon: BRAND_ICONS.codex,
      },
      {
        id: "s3",
        dot: "#A9ADB8",
        title: zh ? "fuyu-plugins · 修复歌词偏移" : "fuyu-plugins · fix lyric sync",
        tool: "",
        model: "Antigravity",
        meta: zh ? "42 分" : "42m",
        icon: BRAND_ICONS.antigravity,
      },
    ];

    return (
      <div className="real-panel real-agent-panel">
        <div className="real-approval-strip">
          <div className="real-approval-top">
            <img src={approval.icon} alt={approval.agent} className="real-brand-img" />
            <strong>{approval.agent}</strong>
            <span className="real-tag mono">{approval.host}</span>
            <span className={`real-ap-state state-${approval.state} mono`}>
              {approval.state === "pending"
                ? zh ? "等待批准" : "AWAITING"
                : approval.state === "approved"
                  ? zh ? "已放行" : "APPROVED"
                  : zh ? "已拒绝" : "DENIED"}
            </span>
          </div>
          <div className="real-approval-cmd mono">
            <Terminal size={12} />
            <code>{approval.command}</code>
          </div>
          <div className="real-approval-btns">
            {approval.state === "pending" ? (
              <>
                <button type="button" className="r-btn r-btn-deny" onClick={() => props.onDecideApproval("denied")}>
                  <X size={13} /> {zh ? "拒绝" : "Deny"}
                </button>
                <button type="button" className="r-btn r-btn-allow" onClick={() => props.onDecideApproval("approved")}>
                  <Check size={13} /> {zh ? "允许" : "Allow"}
                </button>
              </>
            ) : (
              <button type="button" className="r-btn r-btn-cyan" onClick={props.onSpawnApproval}>
                <Sparkles size={13} /> {zh ? "触发下一条审批" : "Next Approval"}
              </button>
            )}
            <button
              type="button"
              className={`r-btn r-btn-subtle ${props.phonePushed ? "active" : ""}`}
              onClick={props.onPushPhone}
            >
              <Smartphone size={12} />
              {props.phonePushed ? (zh ? "已推手机" : "Pushed") : (zh ? "推到手机" : "Push Mobile")}
            </button>
          </div>
        </div>

        <div className="real-session-list">
          {sessions.map((s) => (
            <div key={s.id} className="real-session-row">
              <div className="real-sess-left">
                <i className="real-sess-dot" style={{ background: s.dot, boxShadow: `0 0 8px ${s.dot}` }} />
                <div>
                  <div className="real-sess-title">{s.title}</div>
                  {s.tool && <div className="real-sess-tool mono">{s.tool}</div>}
                </div>
              </div>
              <div className="real-sess-right">
                <span className="real-model-chip mono">{s.model}</span>
                <span className="real-sess-meta">{s.meta}</span>
                <img src={s.icon} alt="" className="real-brand-img-sm" />
                <Trash2 size={12} className="real-sess-trash" />
              </div>
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (tab === "todo") {
    const activeItems = props.todos.filter((t) => !t.done && (todoFilter === "all" || t.temp));
    const doneItems = props.todos.filter((t) => t.done);
    const total = props.todos.length;
    const pct = total ? Math.round((doneItems.length / total) * 100) : 0;

    return (
      <div className="real-panel real-todo-panel">
        <div className="real-subbar">
          <div className="real-subtabs">
            <button
              type="button"
              className={todoView === "today" ? "active" : ""}
              onClick={() => {
                sfx.click();
                setTodoView("today");
              }}
            >
              {zh ? "今天" : "Today"} <span className="real-count-pill">{activeItems.length}</span>
            </button>
            <button
              type="button"
              className={todoView === "notes" ? "active" : ""}
              onClick={() => {
                sfx.click();
                setTodoView("notes");
              }}
            >
              {zh ? "笔记" : "Notes"}
            </button>
            <button
              type="button"
              className={todoView === "archive" ? "active" : ""}
              onClick={() => {
                sfx.click();
                setTodoView("archive");
              }}
            >
              {zh ? "归档" : "Archive"}
            </button>
          </div>
          <div className="real-todo-progress">
            <span className="real-prog-bar"><i style={{ width: `${pct}%` }} /></span>
            <span>{zh ? `今天完成 ${doneItems.length}/${total}` : `${doneItems.length}/${total} done`}</span>
          </div>
        </div>

        {todoView === "notes" ? (
          <textarea
            className="real-note-editor"
            value={props.dailyNote}
            onChange={(e) => props.onDailyNoteChange(e.target.value)}
            rows={6}
            placeholder={zh ? "记录今天的灵感、会议纪要或命令行片段…" : "Write daily notes, snippets or ideas..."}
          />
        ) : todoView === "archive" ? (
          <div className="real-archive-list">
            <div className="real-archive-item">
              <span className="mono">2026-11-29</span>
              <span>{zh ? "完成 6/6 项 · 含 v3 插件热重载验收" : "Completed 6/6 · v3 plugin HMR verified"}</span>
            </div>
            <div className="real-archive-item">
              <span className="mono">2026-11-28</span>
              <span>{zh ? "完成 5/5 项 · 像素水母 DPI 物理对齐" : "Completed 5/5 · Pixel jellyfish DPI fit"}</span>
            </div>
          </div>
        ) : (
          <>
            <form
              className="real-todo-input"
              onSubmit={(e) => {
                e.preventDefault();
                props.onAddTodo();
              }}
            >
              <span className="real-plus">+</span>
              <input
                type="text"
                value={props.newTodo}
                onChange={(e) => props.onNewTodoChange(e.target.value)}
                placeholder={zh ? "添加待办，回车保存" : "Add todo, press Enter"}
              />
              <span className="real-input-chip">{zh ? "临时" : "Quick"}</span>
              <span className="real-input-chip"><CalendarIcon size={11} /> {zh ? "今天" : "Today"}</span>
            </form>

            <div className="real-chip-row">
              <button
                type="button"
                className={todoFilter === "all" ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  setTodoFilter("all");
                }}
              >
                {zh ? "全部" : "All"}
              </button>
              <button
                type="button"
                className={todoFilter === "temp" ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  setTodoFilter("temp");
                }}
              >
                {zh ? "临时" : "Quick"}
              </button>
            </div>

            <div className="real-todo-rows">
              {activeItems.map((item) => {
                const label = item.customTitle ?? (zh ? item.titleZh : item.titleEn);
                return (
                  <div key={item.id} className={`real-todo-item ${item.pinned ? "pinned" : ""}`}>
                    <button
                      type="button"
                      className="real-radio"
                      onClick={() => props.onToggleTodo(item.id)}
                      aria-label="Complete todo"
                    />
                    <span className="real-todo-text">{label}</span>
                    <button
                      type="button"
                      className={`real-pin ${item.pinned ? "active" : ""}`}
                      onClick={() => props.onPinTodo(item.id)}
                      title={zh ? "钉到顶部收起条" : "Pin to collapsed bar"}
                    >
                      <Pin size={12} />
                    </button>
                  </div>
                );
              })}
            </div>

            <button
              type="button"
              className="real-done-toggle"
              onClick={() => {
                sfx.click();
                setShowDone((v) => !v);
              }}
            >
              <ChevronDown size={13} className={showDone ? "rotated" : ""} />
              <span>{zh ? `已完成 ${doneItems.length}` : `Completed ${doneItems.length}`}</span>
            </button>

            {showDone && (
              <div className="real-todo-rows done-rows">
                {doneItems.map((item) => (
                  <div key={item.id} className="real-todo-item is-done">
                    <button
                      type="button"
                      className="real-radio checked"
                      onClick={() => props.onToggleTodo(item.id)}
                      aria-label="Restore todo"
                    >
                      <Check size={10} />
                    </button>
                    <span className="real-todo-text">{item.customTitle ?? (zh ? item.titleZh : item.titleEn)}</span>
                  </div>
                ))}
              </div>
            )}
          </>
        )}
      </div>
    );
  }

  if (tab === "music") {
    const track = DEMO_TRACKS[props.trackIdx];
    const lyrics = zh ? track.lyricsZh : track.lyricsEn;
    const curSec = Math.floor((props.progress / 100) * track.durationSec);
    const fmt = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

    return (
      <div className="real-panel real-music-panel">
        <div className="real-music-header">
          <div className="real-album-art" aria-hidden="true">
            <svg viewBox="0 0 56 56" width="52" height="52">
              <defs>
                <linearGradient id="real-island-art" x1="0" y1="0" x2="1" y2="1">
                  <stop offset="0" stopColor="#ff9b7a" />
                  <stop offset="0.55" stopColor="#b0489e" />
                  <stop offset="1" stopColor="#35256b" />
                </linearGradient>
              </defs>
              <rect width="56" height="56" rx="11" fill="url(#real-island-art)" />
              <path d="M6 40 Q22 25 36 33 Q44 37 50 40 L50 44 L6 44 Z" fill="#17223a" />
            </svg>
          </div>
          <div>
            <div className="real-music-title">{zh ? track.titleZh : track.titleEn}</div>
            <div className="real-music-artist">{zh ? track.artistZh : track.artistEn}</div>
          </div>
        </div>

        <div className="real-lyrics-center">
          <div className="real-lyric-active">{lyrics[props.lyricIdx % lyrics.length]}</div>
          <div className="real-lyric-next">{lyrics[(props.lyricIdx + 1) % lyrics.length]}</div>
        </div>

        <div className="real-scrubber-row mono">
          <span>{fmt(curSec)}</span>
          <input
            type="range"
            min={0}
            max={100}
            value={Math.round(props.progress)}
            onChange={(e) => props.onSeek(Number(e.target.value))}
            aria-label="Audio progress"
          />
          <span>{fmt(track.durationSec)}</span>
        </div>

        <div className="real-music-transport">
          <button type="button" onClick={() => props.onStepTrack(-1)} aria-label="Previous">
            <SkipBack size={18} />
          </button>
          <button type="button" className="real-play-circle" onClick={props.onTogglePlay} aria-label="Play or pause">
            {props.playing ? <Pause size={18} /> : <Play size={18} />}
          </button>
          <button type="button" onClick={() => props.onStepTrack(1)} aria-label="Next">
            <SkipForward size={18} />
          </button>
        </div>
      </div>
    );
  }

  const days = [
    { d: 28, lunar: "十九" },
    { d: 29, lunar: "二十" },
    { d: 30, lunar: "廿一", today: true },
    { d: 1, lunar: "廿二" },
    { d: 2, lunar: "廿三" },
    { d: 3, lunar: "廿四" },
    { d: 4, lunar: "大雪", festival: true },
  ];

  return (
    <div className="real-panel real-calendar-panel">
      <div className="real-cal-meeting">
        <div>
          <span className="real-cal-badge mono">T-04:18 · LIVE</span>
          <strong>{zh ? "浮屿 v0.3.15 视觉与插件评审会" : "Fuyu v0.3.15 Design & Plugin Review"}</strong>
          <span className="real-cal-sub">15:00 – 15:45 · {zh ? "302 会议室 / 飞书会议" : "Room 302 / Online"}</span>
        </div>
        <button type="button" className="r-btn r-btn-allow" onClick={props.onJoinMeeting}>
          <Video size={13} /> {zh ? "一键入会" : "Join Now"}
        </button>
      </div>

      <div className="real-cal-strip">
        {days.map((item) => (
          <div key={item.d} className={`real-cal-day ${item.today ? "today" : ""}`}>
            <strong className="mono">{item.d}</strong>
            <span className={item.festival ? "festival" : ""}>{zh ? item.lunar : item.today ? "TODAY" : "DEC"}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
