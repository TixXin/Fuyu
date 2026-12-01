import { useEffect, useState } from "react";
import {
  Bot,
  CheckSquare,
  Music2,
  MessageSquare,
  ClipboardList,
  Languages,
  Sliders,
  ChevronUp,
  ChevronDown,
  Monitor,
  Apple,
  Sparkles,
  Volume2,
  Sun,
  ShieldAlert,
  BatteryCharging,
} from "lucide-react";
import { JellyfishAvatar } from "../JellyfishAvatar";
import {
  DEMO_MESSAGES,
  DEMO_TRACKS,
  JELLY_MOOD_META,
  TRANSLATION_PRESETS,
  type DemoMessage,
  type JellyMood,
  type JellyStyle,
  type Lang,
} from "../../data/siteData";
import {
  SandboxTabs,
  type AgentApproval,
  type SandboxTabId,
  type StagedFile,
  type TodoItem,
} from "./SandboxTabs";
import { sfx } from "../../utils/sfx";
import "./IslandSandbox.css";

interface IslandSandboxProps {
  lang: Lang;
  liveMood: JellyMood;
  onChangeMood: (m: JellyMood) => void;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
  onStatusBroadcast: (text: string, playing: boolean) => void;
}

const APPROVAL_QUEUE: Array<{ agent: string; host: string; command: string }> = [
  { agent: "Claude Code", host: "local · Fuyu", command: "pnpm heavy -- cargo test --manifest-path src-tauri/Cargo.toml" },
  { agent: "Codex CLI", host: "ssh://gpu-node-02", command: "git commit -m 'feat(plugins): expose v3 telemetry slot'" },
  { agent: "Cursor Agent", host: "local · webview", command: "pnpm test:changed && pnpm mq:pending" },
];

export function IslandSandbox({
  lang,
  liveMood,
  onChangeMood,
  jellyStyle,
  onChangeJellyStyle,
  onStatusBroadcast,
}: IslandSandboxProps) {
  const zh = lang === "zh";
  const [osMode, setOsMode] = useState<"macos" | "windows">("macos");
  const [expanded, setExpanded] = useState(true);
  const [tab, setTab] = useState<SandboxTabId>("agent");

  const [approvalIdx, setApprovalIdx] = useState(0);
  const [approval, setApproval] = useState<AgentApproval>({
    id: "ap-0",
    ...APPROVAL_QUEUE[0],
    state: "pending",
  });
  const [phonePushed, setPhonePushed] = useState(false);

  const [todos, setTodos] = useState<TodoItem[]>([
    { id: "t-1", title: zh ? "评审 v3 插件市场签名流程" : "Review v3 plugin market signing", done: false, pinned: true },
    { id: "t-2", title: zh ? "验收 macOS 15 像素水母菜单栏图标" : "Verify macOS 15 pixel jellyfish menubar", done: true, pinned: false },
    { id: "t-3", title: zh ? "整理浮屿 0.3.15 更新日志" : "Draft Fuyu 0.3.15 release notes", done: false, pinned: false },
  ]);
  const [newTodo, setNewTodo] = useState("");
  const [focusSec, setFocusSec] = useState(25 * 60);
  const [focusRunning, setFocusRunning] = useState(false);

  const [trackIdx, setTrackIdx] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [progress, setProgress] = useState(34);
  const [lyricIdx, setLyricIdx] = useState(0);

  const [messages, setMessages] = useState<DemoMessage[]>(DEMO_MESSAGES);
  const [replyDraft, setReplyDraft] = useState("");
  const [toastPill, setToastPill] = useState<{ title: string; body: string; color: string } | null>(null);

  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [stagedFiles, setStagedFiles] = useState<StagedFile[]>([
    { id: "f-init", name: "island-spec-v3.pdf", size: "4.8 MB", kind: "PDF" },
  ]);

  const [translateSrc, setTranslateSrc] = useState(TRANSLATION_PRESETS[0].src);
  const [translateTarget, setTranslateTarget] = useState<"zh" | "en" | "ja" | "ko">("zh");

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

  const pinnedTodo = todos.find((t) => t.pinned && !t.done);
  const currentTrack = DEMO_TRACKS[trackIdx];

  const collapsedSummary = hudFlash
    ? hudFlash.label
    : approval.state === "pending" && liveMood === "waiting"
      ? `${approval.agent} · ${zh ? "等待审批" : "Approval needed"}`
      : playing
        ? `${currentTrack.lyrics[lyricIdx % currentTrack.lyrics.length]}`
        : pinnedTodo
          ? pinnedTodo.title
          : zh
            ? "浮屿待命中 · 点击展开"
            : "Fuyu Idle · Click to Expand";

  useEffect(() => {
    onStatusBroadcast(collapsedSummary, playing);
  }, [collapsedSummary, playing, onStatusBroadcast]);

  const showToast = (title: string, body: string, color: string) => {
    setToastPill({ title, body, color });
    window.setTimeout(() => {
      setToastPill((curr) => (curr?.body === body ? null : curr));
    }, 3600);
  };

  const handleDecideApproval = (decision: "approved" | "denied") => {
    setApproval((prev) => ({ ...prev, state: decision }));
    if (decision === "approved") {
      sfx.approve();
      onChangeMood("completed");
      showToast(
        approval.agent,
        zh ? "命令已放行 · 正在终端继续执行" : "Command approved · Resuming terminal",
        "#5ED69E",
      );
    } else {
      sfx.deny();
      onChangeMood("failed");
      showToast(
        approval.agent,
        zh ? "已拦截该操作 · 会话已安全暂停" : "Action blocked · Session paused safely",
        "#F2554C",
      );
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
        label: next ? (zh ? "麦克风占用 · Zoom" : "Mic in use · Zoom") : (zh ? "隐私传感器已释放" : "Sensors Released"),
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

  const tabs: Array<{ id: SandboxTabId; icon: typeof Bot; labelZh: string; labelEn: string }> = [
    { id: "agent", icon: Bot, labelZh: "AI 审批", labelEn: "Agents" },
    { id: "todo", icon: CheckSquare, labelZh: "待办专注", labelEn: "Todos" },
    { id: "music", icon: Music2, labelZh: "音乐歌词", labelEn: "Music" },
    { id: "messages", icon: MessageSquare, labelZh: "全渠道消息", labelEn: "Messages" },
    { id: "clipboard", icon: ClipboardList, labelZh: "剪贴板中转", labelEn: "Clipboard" },
    { id: "translate", icon: Languages, labelZh: "快捷翻译", labelEn: "Translate" },
    { id: "hud", icon: Sliders, labelZh: "系统 HUD", labelEn: "Sys HUD" },
  ];

  const moods: JellyMood[] = ["waiting", "running", "compacting", "completed", "failed", "idle"];

  return (
    <section id="sandbox" className="section sandbox-section">
      <div className="container">
        <div className="section-header">
          <div className="hud-tag">
            <span className="hud-tag-dot" />
            <span>FIG 01 // INTERACTIVE ORBITAL SANDBOX</span>
          </div>
          <h2 className="section-title">
            {zh ? "无需下载，立刻上手体验整座浮屿" : "Experience the Real Island, Right in Your Browser"}
          </h2>
          <p className="section-sub">
            {zh
              ? "这不是静态截图。直接点击展开或收起顶部小岛，审批一条真实的 AI Agent 命令、切歌看实时歌词、添加待办、拖放中转文件，或拉动音量亮度感受系统级 HUD。"
              : "Not a static mockup. Expand or tuck the island, approve a live AI Agent command, scrub synced lyrics, pin todos, stage files, or trigger live system HUD capsules."}
          </p>
        </div>

        <div className="sandbox-toolbar glass-panel">
          <div className="sb-tool-group">
            <span className="sb-tool-label mono">{zh ? "桌面环境" : "OS FRAME"}</span>
            <div className="sb-seg">
              <button
                type="button"
                className={osMode === "macos" ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  setOsMode("macos");
                }}
              >
                <Apple size={13} /> macOS 15
              </button>
              <button
                type="button"
                className={osMode === "windows" ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  setOsMode("windows");
                }}
              >
                <Monitor size={13} /> Windows 11
              </button>
            </div>
          </div>

          <div className="sb-tool-group">
            <span className="sb-tool-label mono">{zh ? "水母画风" : "JELLY STYLE"}</span>
            <div className="sb-seg">
              <button
                type="button"
                className={jellyStyle === "vector" ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  onChangeJellyStyle("vector");
                }}
              >
                {zh ? "矢量" : "Vector"}
              </button>
              <button
                type="button"
                className={jellyStyle === "pixel" ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  onChangeJellyStyle("pixel");
                }}
              >
                {zh ? "像素" : "Pixel"}
              </button>
            </div>
          </div>

          <div className="sb-tool-group">
            <span className="sb-tool-label mono">{zh ? "状态灯模拟" : "STATUS MOOD"}</span>
            <div className="sb-mood-dots">
              {moods.map((m) => (
                <button
                  key={m}
                  type="button"
                  className={`sb-mood-pill ${liveMood === m ? "active" : ""}`}
                  onClick={() => {
                    sfx.click();
                    onChangeMood(m);
                  }}
                  title={zh ? JELLY_MOOD_META[m].labelZh : JELLY_MOOD_META[m].labelEn}
                >
                  <i style={{ background: JELLY_MOOD_META[m].color }} />
                  <span>{zh ? JELLY_MOOD_META[m].labelZh : JELLY_MOOD_META[m].labelEn}</span>
                </button>
              ))}
            </div>
          </div>

          <button
            type="button"
            className="sb-toggle-expand mono"
            onClick={() => {
              if (expanded) sfx.collapse();
              else sfx.expand();
              setExpanded((v) => !v);
            }}
          >
            {expanded ? <ChevronUp size={15} /> : <ChevronDown size={15} />}
            {expanded ? (zh ? "收起小岛" : "Tuck Island") : (zh ? "展开小岛" : "Expand Island")}
          </button>
        </div>

        <div className={`desktop-stage glass-panel hud-corners os-${osMode}`}>
          <div className="desktop-menubar mono">
            <div className="dm-left">
              <span>{osMode === "macos" ? "  Fuyu Workspace" : "⊞  Fuyu Desktop"}</span>
              <span className="dm-muted">Cursor · Ghostty · Arc</span>
            </div>
            <div className="dm-right">
              {micActive && <span className="dm-mic-dot" title="Mic Active" />}
              <span>Wi-Fi</span>
              <span>{airpodsPct}%</span>
              <span>21:42</span>
            </div>
          </div>

          <div className="island-anchor">
            <div className={`fuyu-island ${expanded ? "is-expanded" : "is-collapsed"}`}>
              <div
                className="island-top-bar"
                onClick={() => {
                  if (expanded) sfx.collapse();
                  else sfx.expand();
                  setExpanded((v) => !v);
                }}
              >
                <div className="island-top-left">
                  <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={30} />
                  {hudFlash ? (
                    <span className="island-hud-inline mono">
                      {hudFlash.icon === "vol" && <Volume2 size={14} />}
                      {hudFlash.icon === "sun" && <Sun size={14} />}
                      {hudFlash.icon === "priv" && <ShieldAlert size={14} />}
                      {hudFlash.icon === "bat" && <BatteryCharging size={14} />}
                      <span>{hudFlash.label}</span>
                      <span className="island-hud-meter">
                        <i style={{ width: `${hudFlash.value}%` }} />
                      </span>
                    </span>
                  ) : (
                    <span className="island-summary-text">{collapsedSummary}</span>
                  )}
                </div>

                <div className="island-top-right">
                  {playing && (
                    <span className="nav-island-eq" aria-hidden="true">
                      <i />
                      <i />
                      <i />
                      <i />
                    </span>
                  )}
                  <span className="island-expand-hint mono">
                    {expanded ? (zh ? "收起" : "TUCK") : (zh ? "展开" : "OPEN")}
                  </span>
                </div>
              </div>

              {expanded && (
                <div className="island-expanded-body">
                  <div className="island-tabs" role="tablist">
                    {tabs.map((item) => {
                      const Icon = item.icon;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          role="tab"
                          aria-selected={tab === item.id}
                          className={`island-tab-btn ${tab === item.id ? "active" : ""}`}
                          onClick={() => {
                            sfx.click();
                            setTab(item.id);
                          }}
                        >
                          <Icon size={14} />
                          <span>{zh ? item.labelZh : item.labelEn}</span>
                        </button>
                      );
                    })}
                  </div>

                  <SandboxTabs
                    tab={tab}
                    lang={lang}
                    approval={approval}
                    onDecideApproval={handleDecideApproval}
                    onSpawnApproval={handleSpawnApproval}
                    onPushPhone={() => {
                      sfx.ping();
                      setPhonePushed(true);
                      showToast(
                        "cc-connect · Mobile Push",
                        zh ? "已推送审批卡片到你的 Telegram & iPhone Bark" : "Approval card delivered to Telegram & Bark",
                        "#00C2FF",
                      );
                    }}
                    phonePushed={phonePushed}
                    todos={todos}
                    newTodo={newTodo}
                    onNewTodoChange={setNewTodo}
                    onAddTodo={() => {
                      const clean = newTodo.trim();
                      if (!clean) return;
                      sfx.approve();
                      setTodos((prev) => [{ id: `t-${Date.now()}`, title: clean, done: false, pinned: false }, ...prev]);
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
                    focusSec={focusSec}
                    focusRunning={focusRunning}
                    onToggleFocus={() => {
                      sfx.click();
                      setFocusRunning((r) => !r);
                    }}
                    trackIdx={trackIdx}
                    playing={playing}
                    progress={progress}
                    lyricIdx={lyricIdx}
                    onTogglePlay={() => {
                      sfx.click();
                      setPlaying((p) => !p);
                    }}
                    onStepTrack={(delta) => {
                      sfx.click();
                      setTrackIdx((i) => (i + delta + DEMO_TRACKS.length) % DEMO_TRACKS.length);
                      setProgress(0);
                      setLyricIdx(0);
                    }}
                    onSeek={(pct) => setProgress(pct)}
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
                          color: "#00FFC8",
                          sender: zh ? "我 → 林深" : "Me → Lin",
                          textZh: clean,
                          textEn: clean,
                          time: zh ? "刚刚" : "now",
                          unread: false,
                        },
                        ...prev,
                      ]);
                      setReplyDraft("");
                    }}
                    onSimulateIncoming={() => {
                      sfx.ping();
                      const incoming: DemoMessage = {
                        id: `m-${Date.now()}`,
                        app: "Feishu",
                        appZh: "飞书",
                        color: "#00D6B9",
                        sender: zh ? "发布机器人" : "Release Bot",
                        textZh: "macOS aarch64 与 Windows x64 构建已就绪，点击查看！",
                        textEn: "macOS aarch64 & Windows x64 artifacts ready!",
                        time: zh ? "刚刚" : "now",
                        unread: true,
                      };
                      setMessages((prev) => [incoming, ...prev]);
                      showToast(
                        `${zh ? incoming.appZh : incoming.app} · ${incoming.sender}`,
                        zh ? incoming.textZh : incoming.textEn,
                        incoming.color,
                      );
                    }}
                    copiedId={copiedId}
                    onCopyClip={(id, text) => {
                      sfx.click();
                      setCopiedId(id);
                      if (navigator.clipboard) {
                        void navigator.clipboard.writeText(text).catch(() => {});
                      }
                      window.setTimeout(() => setCopiedId((c) => (c === id ? null : c)), 1400);
                    }}
                    stagedFiles={stagedFiles}
                    onStageSampleFile={(file) => {
                      sfx.approve();
                      setStagedFiles((prev) =>
                        prev.some((f) => f.name === file.name) ? prev : [...prev, { ...file, id: `${file.id}-${Date.now()}` }],
                      );
                    }}
                    onRemoveFile={(id) => {
                      sfx.click();
                      setStagedFiles((prev) => prev.filter((f) => f.id !== id));
                    }}
                    translateSrc={translateSrc}
                    translateTarget={translateTarget}
                    onTranslateSrcChange={setTranslateSrc}
                    onTranslateTargetChange={setTranslateTarget}
                    volume={volume}
                    brightness={brightness}
                    capsLock={capsLock}
                    micActive={micActive}
                    airpodsPct={airpodsPct}
                    onTriggerHud={handleTriggerHud}
                    onMoodHint={onChangeMood}
                  />
                </div>
              )}
            </div>

            {toastPill && (
              <div className="island-toast-pill" style={{ borderColor: `${toastPill.color}66` }}>
                <span className="island-toast-dot" style={{ background: toastPill.color }} />
                <div>
                  <strong className="mono">{toastPill.title}</strong>
                  <p>{toastPill.body}</p>
                </div>
              </div>
            )}
          </div>

          <div className="desktop-bg-windows" aria-hidden="true">
            <div className="mock-win mock-win-code">
              <div className="mock-win-bar mono">
                <i />
                <i />
                <i />
                <span>src-tauri/src/plugin_kernel/host.rs — Fuyu</span>
              </div>
              <pre className="mono">{`pub async fn mount_island_slot(slot: &str) -> Result<SlotHandle> {
  let kernel = CordisKernel::shared().await?;
  kernel.register_telemetry("agent-status", 17).await?;
  Ok(kernel.open_orbital_surface(slot))
}`}</pre>
            </div>
            <div className="mock-win mock-win-term">
              <div className="mock-win-bar mono">
                <i />
                <i />
                <i />
                <span>zsh — claude-code · ssh://gpu-node-02</span>
              </div>
              <pre className="mono">{`● fuyu-hook: connected (0.4ms)
● watching 17 harnesses · idle RAM 16.2 MB
▶ awaiting approval in top island...`}</pre>
            </div>
          </div>

          <div className="desktop-quick-hint mono">
            <Sparkles size={13} />
            <span>
              {zh
                ? "提示：点击上方小岛顶部条可随时切换收起 / 展开，状态实时同步到页面最顶端的轨道导航胶囊"
                : "Tip: Click the island top bar to toggle collapse/expand — state syncs live with the top orbital capsule"}
            </span>
          </div>
        </div>
      </div>
    </section>
  );
}
