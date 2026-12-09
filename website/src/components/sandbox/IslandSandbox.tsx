import { useEffect, useState } from "react";
import {
  ListChecks,
  Music,
  Calendar,
  ClipboardList,
  Inbox,
  Settings,
  Bell,
  Languages,
  Timer,
  Minus,
  Monitor,
  Apple,
  Volume2,
  Sun,
  ShieldAlert,
  BatteryCharging,
  CheckCheck,
  ChevronRight,
  Pin,
  X,
  ScanText,
} from "lucide-react";
import { JellyfishAvatar } from "../JellyfishAvatar";
import {
  BRAND_ICONS,
  DEMO_CLIPBOARD,
  DEMO_MESSAGES,
  DEMO_TRACKS,
  TRANSLATION_PRESETS,
  type DemoClipboardItem,
  type DemoMessage,
  type JellyMood,
  type JellyStyle,
  type Lang,
} from "../../data/siteData";
import { SandboxPanelsPrimary, type AgentApproval, type TodoItem } from "./SandboxPanelsPrimary";
import { SandboxPanelsUtility, type StagedFile } from "./SandboxPanelsUtility";
import { sfx } from "../../utils/sfx";
import "./IslandSandbox.css";

type RealTabId =
  | "agent"
  | "todo"
  | "music"
  | "calendar"
  | "clipboard"
  | "shelf"
  | "messages"
  | "translate"
  | "timer"
  | "hud";

export type SandboxScenario = "agent" | "music" | "popup" | "shelf" | "collapsed";

interface IslandSandboxProps {
  lang: Lang;
  liveMood: JellyMood;
  onChangeMood: (m: JellyMood) => void;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
  scenarioRequest?: { kind: SandboxScenario; seq: number } | null;
}

const APPROVAL_QUEUE = [
  { agent: "Claude Code", icon: BRAND_ICONS.claude, host: "local · Fuyu", command: "pnpm heavy -- cargo test --manifest-path src-tauri/Cargo.toml" },
  { agent: "Codex CLI", icon: BRAND_ICONS.codex, host: "ssh://gpu-node-02", command: "git commit -m 'feat(plugins): expose v3 telemetry slot'" },
  { agent: "Cursor", icon: BRAND_ICONS.cursor, host: "local · webview", command: "pnpm test:changed && pnpm mq:pending" },
];

const DESKTOP_FILES: StagedFile[] = [
  { id: "df-1", name: "fuyu-v3-spec.fig", size: "14.2 MB", kind: "FIG" },
  { id: "df-2", name: "orbit-demo.mp4", size: "8.6 MB", kind: "MP4" },
  { id: "df-3", name: "weather.fuyu", size: "312 KB", kind: "PKG" },
];

export function IslandSandbox({
  lang,
  liveMood,
  onChangeMood,
  jellyStyle,
  onChangeJellyStyle,
  scenarioRequest,
}: IslandSandboxProps) {
  const zh = lang === "zh";
  const [osMode, setOsMode] = useState<"macos" | "windows">("macos");
  const [islandState, setIslandState] = useState<"expanded" | "collapsed" | "popup">("expanded");
  const [tab, setTab] = useState<RealTabId>("agent");
  const [pinnedShot, setPinnedShot] = useState(false);

  const [approvalIdx, setApprovalIdx] = useState(0);
  const [approval, setApproval] = useState<AgentApproval>({
    id: "ap-0",
    ...APPROVAL_QUEUE[0],
    state: "pending",
  });
  const [phonePushed, setPhonePushed] = useState(false);

  const [todos, setTodos] = useState<TodoItem[]>([
    { id: "t-1", titleZh: "写完发布说明", titleEn: "Finish release notes", done: false, pinned: true },
    { id: "t-2", titleZh: "回复 issue #44", titleEn: "Reply to issue #44", done: false, pinned: false, temp: true },
    { id: "t-3", titleZh: "给插件市场加搜索", titleEn: "Add search to plugin market", done: false, pinned: false },
    { id: "t-4", titleZh: "验收 macOS 像素水母图标", titleEn: "Verify macOS pixel jellyfish", done: true, pinned: false },
  ]);
  const [newTodo, setNewTodo] = useState("");
  const [dailyNote, setDailyNote] = useState(
    "• Fuyu v3 Cordis 内核已稳定，待真机验收\n• 剪贴板快捷键：Ctrl+Shift+V",
  );
  const [focusSec, setFocusSec] = useState(25 * 60);
  const [focusRunning, setFocusRunning] = useState(false);

  const [trackIdx, setTrackIdx] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [progress, setProgress] = useState(24);
  const [lyricIdx, setLyricIdx] = useState(1);

  const [messages, setMessages] = useState<DemoMessage[]>(DEMO_MESSAGES);
  const [replyDraft, setReplyDraft] = useState("");
  const [popupMsg, setPopupMsg] = useState<DemoMessage>(DEMO_MESSAGES[0]);

  const [clipItems, setClipItems] = useState<DemoClipboardItem[]>(DEMO_CLIPBOARD);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [stagedFiles, setStagedFiles] = useState<StagedFile[]>([
    { id: "f-init", name: "island-spec-v3.pdf", size: "4.8 MB", kind: "PDF" },
  ]);
  const [islandDragHot, setIslandDragHot] = useState(false);

  const [translateSrc, setTranslateSrc] = useState(TRANSLATION_PRESETS[0].src);

  const [volume, setVolume] = useState(72);
  const [brightness, setBrightness] = useState(84);
  const [capsLock, setCapsLock] = useState(false);
  const [micActive, setMicActive] = useState(true);
  const [airpodsPct, setAirpodsPct] = useState(92);
  const [hudFlash, setHudFlash] = useState<{ label: string; value: number; icon: "vol" | "sun" | "caps" | "priv" | "bat" } | null>(null);

  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => {
      setProgress((p) => {
        const next = p + 0.8;
        if (next >= 100) {
          setTrackIdx((i) => (i + 1) % DEMO_TRACKS.length);
          setLyricIdx(0);
          return 0;
        }
        return next;
      });
    }, 900);
    return () => window.clearInterval(id);
  }, [playing]);

  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => {
      setLyricIdx((i) => (i + 1) % 4);
    }, 3400);
    return () => window.clearInterval(id);
  }, [playing]);

  useEffect(() => {
    if (!focusRunning) return;
    const id = window.setInterval(() => {
      setFocusSec((s) => (s > 0 ? s - 1 : 25 * 60));
    }, 1000);
    return () => window.clearInterval(id);
  }, [focusRunning]);

  useEffect(() => {
    if (!scenarioRequest) return;
    const { kind } = scenarioRequest;
    if (kind === "collapsed") {
      setIslandState("collapsed");
      return;
    }
    if (kind === "popup") {
      setPopupMsg(DEMO_MESSAGES[0]);
      setIslandState("popup");
      return;
    }
    setIslandState("expanded");
    setTab(kind);
  }, [scenarioRequest]);

  const track = DEMO_TRACKS[trackIdx];
  const currentLyric = (zh ? track.lyricsZh : track.lyricsEn)[lyricIdx % 4];
  const pinnedTodo = todos.find((t) => t.pinned && !t.done);
  const unreadCount = messages.filter((m) => m.unread).length;

  const barText = hudFlash
    ? hudFlash.label
    : playing
      ? `♪ ${currentLyric}`
      : approval.state === "pending" && liveMood === "waiting"
        ? `${approval.agent} · ${zh ? "等待审批" : "Approval needed"}`
        : pinnedTodo
          ? pinnedTodo.customTitle ?? (zh ? pinnedTodo.titleZh : pinnedTodo.titleEn)
          : zh ? "浮屿待命中" : "Fuyu Ready";

  const triggerPopupMessage = () => {
    sfx.ping();
    const incoming: DemoMessage = {
      id: `m-${Date.now()}`,
      app: "QQ",
      appZh: "QQ",
      icon: BRAND_ICONS.qq,
      color: "#38BDF8",
      senderZh: "小林",
      senderEn: "Lin",
      textZh: "下午三点的评审，会议室改到 302 了",
      textEn: "3 PM design review moved to Room 302",
      time: "10:24",
      unread: true,
    };
    setPopupMsg(incoming);
    setMessages((prev) => [incoming, ...prev]);
    setIslandState("popup");
  };

  const handleDecideApproval = (decision: "approved" | "denied") => {
    setApproval((prev) => ({ ...prev, state: decision }));
    if (decision === "approved") {
      sfx.approve();
      onChangeMood("completed");
    } else {
      sfx.deny();
      onChangeMood("failed");
    }
  };

  const handleSpawnApproval = () => {
    sfx.ping();
    const nextIdx = (approvalIdx + 1) % APPROVAL_QUEUE.length;
    setApprovalIdx(nextIdx);
    setApproval({ id: `ap-${Date.now()}`, ...APPROVAL_QUEUE[nextIdx], state: "pending" });
    setPhonePushed(false);
    onChangeMood("waiting");
  };

  const handleTriggerHud = (kind: "volume" | "brightness" | "caps" | "privacy" | "battery", val?: number) => {
    sfx.click();
    if (kind === "volume" && val !== undefined) {
      setVolume(val);
      setHudFlash({ label: `${zh ? "音量" : "Volume"} ${val}%`, value: val, icon: "vol" });
    } else if (kind === "brightness" && val !== undefined) {
      setBrightness(val);
      setHudFlash({ label: `${zh ? "亮度" : "Brightness"} ${val}%`, value: val, icon: "sun" });
    } else if (kind === "caps") {
      const next = !capsLock;
      setCapsLock(next);
      setHudFlash({ label: next ? "CAPS LOCK ON" : "CAPS LOCK OFF", value: next ? 100 : 0, icon: "caps" });
    } else if (kind === "privacy") {
      const next = !micActive;
      setMicActive(next);
      setHudFlash({
        label: next ? (zh ? "麦克风占用 · Zoom" : "Mic active · Zoom") : (zh ? "传感器已释放" : "Sensors idle"),
        value: next ? 100 : 0,
        icon: "priv",
      });
    } else if (kind === "battery") {
      const next = airpodsPct > 25 ? airpodsPct - 7 : 98;
      setAirpodsPct(next);
      setHudFlash({ label: `AirPods Pro · ${next}%`, value: next, icon: "bat" });
    }
    window.setTimeout(() => setHudFlash(null), 2600);
  };

  const leftTabs: Array<{ id: RealTabId; icon?: typeof ListChecks; isJelly?: boolean; labelZh: string; labelEn: string }> = [
    { id: "agent", isJelly: true, labelZh: "AI Agent", labelEn: "AI Agent" },
    { id: "todo", icon: ListChecks, labelZh: "待办", labelEn: "Todos" },
    { id: "music", icon: Music, labelZh: "音乐", labelEn: "Music" },
    { id: "calendar", icon: Calendar, labelZh: "日历", labelEn: "Calendar" },
    { id: "clipboard", icon: ClipboardList, labelZh: "剪贴板", labelEn: "Clipboard" },
    { id: "shelf", icon: Inbox, labelZh: "文件中转", labelEn: "File Shelf" },
  ];

  return (
    <div id="sandbox" className="studio-display-wrap">
      <div className={`studio-bezel os-${osMode}`}>
        <div className="studio-screen">
          <svg className="studio-horizon-art" viewBox="0 0 1200 620" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
            <defs>
              <linearGradient id="dusk-sky" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor="#0a0d14" />
                <stop offset="56%" stopColor="#121826" />
                <stop offset="80%" stopColor="#1b2333" />
                <stop offset="100%" stopColor="#090b10" />
              </linearGradient>
              <radialGradient id="dusk-glow" cx="50%" cy="68%" r="48%">
                <stop offset="0%" stopColor="rgba(166, 198, 232, 0.16)" />
                <stop offset="100%" stopColor="rgba(166, 198, 232, 0)" />
              </radialGradient>
            </defs>
            <rect width="1200" height="620" fill="url(#dusk-sky)" />
            <rect width="1200" height="620" fill="url(#dusk-glow)" />
            <path d="M0 490 Q240 430 470 476 T940 462 T1200 475 L1200 620 L0 620 Z" fill="#0d111a" opacity="0.82" />
            <path d="M270 505 Q375 432 495 492 Q540 508 585 505 L270 505 Z" fill="#070a11" />
            <line x1="0" y1="505" x2="1200" y2="505" stroke="rgba(255,255,255,0.06)" strokeWidth="1" />
          </svg>

          {osMode === "macos" && (
            <div className="desktop-menubar mono">
              <div className="dm-left">
                <span>  Fuyu</span>
                <span className="dm-muted">File · Edit · View · Window</span>
              </div>
              <div className="dm-right">
                {micActive && <span className="dm-mic-dot" title="Mic Active" />}
                <span>Wi-Fi</span>
                <span>{airpodsPct}%</span>
                <span>10:24</span>
              </div>
            </div>
          )}

          <div
            className="island-anchor"
            onDragOver={(e) => {
              e.preventDefault();
              setIslandDragHot(true);
              setIslandState("expanded");
              setTab("shelf");
            }}
            onDragLeave={() => setIslandDragHot(false)}
            onDrop={(e) => {
              e.preventDefault();
              setIslandDragHot(false);
              const payload = e.dataTransfer.getData("application/x-fuyu-file");
              if (payload) {
                try {
                  const parsed = JSON.parse(payload) as StagedFile;
                  sfx.approve();
                  setStagedFiles((prev) =>
                    prev.some((f) => f.name === parsed.name) ? prev : [...prev, { ...parsed, id: `d-${Date.now()}` }],
                  );
                } catch {
                  return;
                }
              }
            }}
          >
            <div className={`real-fuyu-island state-${islandState} ${islandDragHot ? "drag-hot" : ""}`}>
              <span className="real-ear real-ear-l" aria-hidden="true" />
              <span className="real-ear real-ear-r" aria-hidden="true" />

              {islandState === "collapsed" && (
                <button
                  type="button"
                  className="real-collapsed-bar"
                  onClick={() => {
                    sfx.expand();
                    setIslandState("expanded");
                  }}
                >
                  <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={26} trackCursor={false} />
                  {hudFlash ? (
                    <span className="real-hud-inline mono">
                      {hudFlash.icon === "vol" && <Volume2 size={14} />}
                      {hudFlash.icon === "sun" && <Sun size={14} />}
                      {hudFlash.icon === "priv" && <ShieldAlert size={14} />}
                      {hudFlash.icon === "bat" && <BatteryCharging size={14} />}
                      <span>{hudFlash.label}</span>
                      <span className="real-hud-track"><i style={{ width: `${hudFlash.value}%` }} /></span>
                    </span>
                  ) : (
                    <span className="real-karaoke-wrap">
                      <span className="real-karaoke-dim">{barText}</span>
                      <span className="real-karaoke-lit">{barText}</span>
                    </span>
                  )}
                  <span className={`nav-island-eq ${playing ? "" : "paused"}`} aria-hidden="true">
                    <i /><i /><i /><i /><i />
                  </span>
                </button>
              )}

              {islandState === "popup" && (
                <div className="real-popup-card">
                  <div className="real-popup-head">
                    <strong>{zh ? "新消息" : "New Message"}</strong>
                    <div className="real-popup-actions">
                      <button
                        type="button"
                        onClick={() => {
                          sfx.click();
                          setMessages((prev) => prev.map((m) => ({ ...m, unread: false })));
                          setIslandState("collapsed");
                        }}
                        title={zh ? "全部已读" : "Mark all read"}
                      >
                        <CheckCheck size={14} />
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          sfx.expand();
                          setIslandState("expanded");
                          setTab("messages");
                        }}
                      >
                        {zh ? "全部消息" : "All Messages"} <ChevronRight size={13} />
                      </button>
                    </div>
                  </div>
                  <div
                    className="real-popup-row"
                    onClick={() => {
                      sfx.expand();
                      setIslandState("expanded");
                      setTab("messages");
                    }}
                  >
                    <img src={popupMsg.icon} alt={popupMsg.app} className="real-brand-img" />
                    <div className="real-popup-body">
                      <div className="real-popup-meta">
                        <strong>{zh ? popupMsg.senderZh : popupMsg.senderEn}</strong>
                        <span className="mono">{popupMsg.time}</span>
                      </div>
                      <p>{zh ? popupMsg.textZh : popupMsg.textEn}</p>
                    </div>
                  </div>
                </div>
              )}

              {islandState === "expanded" && (
                <div className="real-expanded-shell">
                  <div className="real-header-bar">
                    <div className="real-header-left" role="tablist">
                      {leftTabs.map((item) => {
                        const Icon = item.icon;
                        return (
                          <button
                            key={item.id}
                            type="button"
                            role="tab"
                            aria-selected={tab === item.id}
                            className={`real-nav-ico ${tab === item.id ? "active" : ""}`}
                            title={zh ? item.labelZh : item.labelEn}
                            onClick={() => {
                              sfx.click();
                              setTab(item.id);
                            }}
                          >
                            {item.isJelly ? (
                              <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={22} trackCursor={false} />
                            ) : (
                              Icon && <Icon size={17} />
                            )}
                          </button>
                        );
                      })}
                    </div>

                    <div className="real-header-right">
                      <button
                        type="button"
                        className={`real-util-btn ${tab === "hud" ? "active" : ""}`}
                        title={zh ? "系统 HUD 与水母设置" : "System HUD & Settings"}
                        onClick={() => { sfx.click(); setTab("hud"); }}
                      >
                        <Settings size={15} />
                      </button>
                      <button
                        type="button"
                        className={`real-util-btn ${tab === "messages" ? "active" : ""}`}
                        title={zh ? "消息中心" : "Messages"}
                        onClick={() => { sfx.click(); setTab("messages"); }}
                      >
                        <Bell size={15} />
                        {unreadCount > 0 && <span className="real-unread-dot" />}
                      </button>
                      <button
                        type="button"
                        className={`real-util-btn ${tab === "translate" ? "active" : ""}`}
                        title={zh ? "快捷翻译" : "Quick Translate"}
                        onClick={() => { sfx.click(); setTab("translate"); }}
                      >
                        <Languages size={15} />
                      </button>
                      <button
                        type="button"
                        className={`real-util-btn ${tab === "timer" ? "active" : ""}`}
                        title={zh ? "专注计时" : "Focus Timer"}
                        onClick={() => { sfx.click(); setTab("timer"); }}
                      >
                        <Timer size={15} />
                      </button>
                      <button
                        type="button"
                        className="real-util-btn"
                        title={zh ? "收起小岛" : "Collapse Island"}
                        onClick={() => {
                          sfx.collapse();
                          setIslandState("collapsed");
                        }}
                      >
                        <Minus size={15} />
                      </button>
                    </div>
                  </div>

                  {tab === "agent" || tab === "todo" || tab === "music" || tab === "calendar" ? (
                    <SandboxPanelsPrimary
                      tab={tab}
                      lang={lang}
                      approval={approval}
                      onDecideApproval={handleDecideApproval}
                      onSpawnApproval={handleSpawnApproval}
                      onPushPhone={() => {
                        sfx.ping();
                        setPhonePushed(true);
                      }}
                      phonePushed={phonePushed}
                      todos={todos}
                      newTodo={newTodo}
                      onNewTodoChange={setNewTodo}
                      onAddTodo={() => {
                        const clean = newTodo.trim();
                        if (!clean) return;
                        sfx.approve();
                        setTodos((prev) => [
                          { id: `t-${Date.now()}`, titleZh: clean, titleEn: clean, customTitle: clean, done: false, pinned: false, temp: true },
                          ...prev,
                        ]);
                        setNewTodo("");
                      }}
                      onToggleTodo={(id) => {
                        sfx.click();
                        setTodos((prev) => prev.map((t) => (t.id === id ? { ...t, done: !t.done } : t)));
                      }}
                      onPinTodo={(id) => {
                        sfx.ping();
                        setTodos((prev) => prev.map((t) => ({ ...t, pinned: t.id === id ? !t.pinned : false })));
                      }}
                      dailyNote={dailyNote}
                      onDailyNoteChange={setDailyNote}
                      trackIdx={trackIdx}
                      playing={playing}
                      progress={progress}
                      lyricIdx={lyricIdx}
                      onTogglePlay={() => { sfx.click(); setPlaying((p) => !p); }}
                      onStepTrack={(d) => {
                        sfx.click();
                        setTrackIdx((i) => (i + d + DEMO_TRACKS.length) % DEMO_TRACKS.length);
                        setProgress(0);
                        setLyricIdx(0);
                      }}
                      onSeek={(pct) => setProgress(pct)}
                      onJoinMeeting={() => {
                        sfx.approve();
                        setHudFlash({ label: zh ? "正在拉起飞书会议…" : "Launching meeting...", value: 100, icon: "priv" });
                        setIslandState("collapsed");
                        window.setTimeout(() => setHudFlash(null), 2400);
                      }}
                    />
                  ) : (
                    <SandboxPanelsUtility
                      tab={tab}
                      lang={lang}
                      clipItems={clipItems}
                      copiedId={copiedId}
                      onCopyClip={(id, text) => {
                        sfx.click();
                        setCopiedId(id);
                        if (navigator.clipboard) void navigator.clipboard.writeText(text).catch(() => {});
                        window.setTimeout(() => setCopiedId((c) => (c === id ? null : c)), 1400);
                      }}
                      onToggleStarClip={(id) => {
                        sfx.click();
                        setClipItems((prev) => prev.map((c) => (c.id === id ? { ...c, starred: !c.starred } : c)));
                      }}
                      stagedFiles={stagedFiles}
                      onStageFile={(file) => {
                        sfx.approve();
                        setStagedFiles((prev) => (prev.some((f) => f.name === file.name) ? prev : [...prev, file]));
                      }}
                      onRemoveFile={(id) => {
                        sfx.click();
                        setStagedFiles((prev) => prev.filter((f) => f.id !== id));
                      }}
                      translateSrc={translateSrc}
                      onTranslateSrcChange={setTranslateSrc}
                      messages={messages}
                      replyDraft={replyDraft}
                      onReplyDraftChange={setReplyDraft}
                      onSendReply={() => {
                        const clean = replyDraft.trim();
                        if (!clean) return;
                        sfx.approve();
                        setMessages((prev) => [
                          {
                            id: `m-${Date.now()}`,
                            app: "WeChat",
                            appZh: "已回复",
                            icon: BRAND_ICONS.wechat,
                            color: "#5ed69e",
                            senderZh: "我 → 小林",
                            senderEn: "Me → Lin",
                            textZh: clean,
                            textEn: clean,
                            time: zh ? "刚刚" : "now",
                            unread: false,
                          },
                          ...prev,
                        ]);
                        setReplyDraft("");
                      }}
                      onSimulatePopup={triggerPopupMessage}
                      focusSec={focusSec}
                      focusRunning={focusRunning}
                      onToggleFocus={() => { sfx.click(); setFocusRunning((r) => !r); }}
                      volume={volume}
                      brightness={brightness}
                      capsLock={capsLock}
                      micActive={micActive}
                      airpodsPct={airpodsPct}
                      onTriggerHud={handleTriggerHud}
                      jellyStyle={jellyStyle}
                      onChangeJellyStyle={onChangeJellyStyle}
                    />
                  )}
                </div>
              )}
            </div>
          </div>

          <div className="desktop-workspace-floor">
            <div className="desktop-drag-files">
              <div className="df-row">
                {DESKTOP_FILES.map((file) => (
                  <div
                    key={file.id}
                    draggable
                    className="df-icon-card"
                    title={zh ? "拖拽或点击暂存到上方小岛" : "Drag or click to stage in island"}
                    onDragStart={(e) => {
                      e.dataTransfer.setData("application/x-fuyu-file", JSON.stringify(file));
                    }}
                    onClick={() => {
                      sfx.approve();
                      setStagedFiles((prev) => (prev.some((f) => f.name === file.name) ? prev : [...prev, file]));
                      setIslandState("expanded");
                      setTab("shelf");
                    }}
                  >
                    <span className="df-badge mono">{file.kind}</span>
                    <strong>{file.name}</strong>
                    <span className="mono">{file.size}</span>
                  </div>
                ))}
              </div>
            </div>

            {pinnedShot && (
              <div className="desktop-pinned-shot">
                <div className="dps-head mono">
                  <span><ScanText size={12} /> PIN · OCR</span>
                  <button type="button" onClick={() => setPinnedShot(false)} aria-label="Close pin">
                    <X size={12} />
                  </button>
                </div>
                <pre className="mono">{`npm create fuyu-plugin@latest
# 屏幕透明阴影贴图 · 支持实时 OCR 识字`}</pre>
              </div>
            )}
          </div>

          {osMode === "macos" ? (
            <div className="macos-dock" aria-hidden="true">
              <img src={BRAND_ICONS.cursor} alt="" />
              <img src={BRAND_ICONS.claude} alt="" />
              <img src={BRAND_ICONS.wechat} alt="" />
              <img src={BRAND_ICONS.qq} alt="" />
              <img src={BRAND_ICONS.telegram} alt="" />
              <img src={BRAND_ICONS.discord} alt="" />
            </div>
          ) : (
            <div className="win11-taskbar mono" aria-hidden="true">
              <div className="win-tb-center">
                <span className="win-start">⊞</span>
                <img src={BRAND_ICONS.cursor} alt="" />
                <img src={BRAND_ICONS.claude} alt="" />
                <img src={BRAND_ICONS.wechat} alt="" />
                <img src={BRAND_ICONS.qq} alt="" />
              </div>
              <div className="win-tb-tray">
                <span>中</span>
                <span>Wi-Fi</span>
                <span>{airpodsPct}%</span>
                <span>10:24</span>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="studio-dock-controls">
        <div className="sd-group">
          <button
            type="button"
            className={osMode === "macos" ? "active" : ""}
            onClick={() => { sfx.click(); setOsMode("macos"); }}
          >
            <Apple size={13} /> macOS 15
          </button>
          <button
            type="button"
            className={osMode === "windows" ? "active" : ""}
            onClick={() => { sfx.click(); setOsMode("windows"); }}
          >
            <Monitor size={13} /> Windows 11
          </button>
        </div>

        <span className="sd-divider" />

        <div className="sd-group">
          <button
            type="button"
            className={islandState === "collapsed" ? "active" : ""}
            onClick={() => { sfx.collapse(); setIslandState("collapsed"); }}
          >
            {zh ? "收起条" : "Collapsed"}
          </button>
          <button
            type="button"
            className={islandState === "expanded" ? "active" : ""}
            onClick={() => { sfx.expand(); setIslandState("expanded"); }}
          >
            {zh ? "展开态" : "Expanded"}
          </button>
          <button
            type="button"
            className={islandState === "popup" ? "active" : ""}
            onClick={triggerPopupMessage}
          >
            {zh ? "新消息弹窗" : "Message Pop"}
          </button>
        </div>

        <span className="sd-divider" />

        <button
          type="button"
          className={`sd-pin-btn ${pinnedShot ? "active" : ""}`}
          onClick={() => {
            sfx.ping();
            setPinnedShot((v) => !v);
          }}
        >
          <Pin size={12} /> {zh ? "截图贴图" : "Pin Shot"}
        </button>

        <span className="sd-hint">
          {zh ? "点击小岛图标自由切换功能，或拖放文件至岛上" : "Click icons inside the island or drag files onto it"}
        </span>
      </div>
    </div>
  );
}
