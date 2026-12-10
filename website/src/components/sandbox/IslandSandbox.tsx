import { useEffect, useState } from "react";
import type { JellyMood, JellyStyle, Lang } from "../../data/siteData";
import {
  DEMO_CLIPBOARD,
  DEMO_MESSAGES,
  DEMO_TRACKS,
  TRANSLATION_PRESETS,
  type DemoClipboardItem,
  type DemoMessage,
} from "../../data/sandboxDemo";
import { SandboxPanelsPrimary } from "./SandboxPanelsPrimary";
import { SandboxPanelsUtility } from "./SandboxPanelsUtility";
import type { AgentApproval, StagedFile, TodoItem } from "./sandboxTypes";
import { CollapsedBar, MacMenubar, PopupCard, StudioHorizon } from "./SandboxIslandBar";
import { IslandHeaderBar, type RealTabId } from "./SandboxIslandHeader";
import { DesktopFloor, DesktopTray, StudioDockControls, type IslandState, type OsMode } from "./SandboxDesktop";
import { APPROVAL_QUEUE, INITIAL_NOTE, INITIAL_TODOS, incomingMessage, replyMessage } from "./sandboxSeed";
import { sfx } from "../../utils/sfx";
import { useSandboxClock } from "./useSandboxClock";
import { useSandboxHud } from "./useSandboxHud";
import "./IslandSandbox.css";
import "./IslandSandboxPanels.css";
import "./IslandSandboxApps.css";
import "./IslandSandboxDesktop.css";

export type SandboxScenario = "agent" | "music" | "popup" | "shelf" | "collapsed";

interface IslandSandboxProps {
  lang: Lang;
  liveMood: JellyMood;
  onChangeMood: (m: JellyMood) => void;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
  scenarioRequest?: { kind: SandboxScenario; seq: number } | null;
}

export function IslandSandbox({
  lang,
  liveMood,
  onChangeMood,
  jellyStyle,
  onChangeJellyStyle,
  scenarioRequest,
}: IslandSandboxProps) {
  const zh = lang === "zh";
  const [osMode, setOsMode] = useState<OsMode>("macos");
  const [islandState, setIslandState] = useState<IslandState>("expanded");
  const [tab, setTab] = useState<RealTabId>("agent");
  const [pinnedShot, setPinnedShot] = useState(false);

  const [approvalIdx, setApprovalIdx] = useState(0);
  const [approval, setApproval] = useState<AgentApproval>({
    id: "ap-0",
    ...APPROVAL_QUEUE[0],
    state: "pending",
  });
  const [phonePushed, setPhonePushed] = useState(false);

  const [todos, setTodos] = useState<TodoItem[]>(INITIAL_TODOS);
  const [newTodo, setNewTodo] = useState("");
  const [dailyNote, setDailyNote] = useState(INITIAL_NOTE);
  const {
    focusSec,
    focusRunning,
    setFocusRunning,
    trackIdx,
    setTrackIdx,
    playing,
    setPlaying,
    progress,
    setProgress,
    lyricIdx,
    setLyricIdx,
  } = useSandboxClock();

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

  const { volume, brightness, capsLock, micActive, airpodsPct, hudFlash, setHudFlash, handleTriggerHud } = useSandboxHud(zh);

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
    const incoming = incomingMessage();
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

  const pickTab = (id: RealTabId) => {
    sfx.click();
    setTab(id);
  };

  const openMessages = () => {
    sfx.expand();
    setIslandState("expanded");
    setTab("messages");
  };

  return (
    <div id="sandbox" className="studio-display-wrap">
      <div className={`studio-bezel os-${osMode}`}>
        <div className="studio-screen">
          <StudioHorizon />

          {osMode === "macos" && <MacMenubar micActive={micActive} airpodsPct={airpodsPct} />}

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
                <CollapsedBar
                  liveMood={liveMood}
                  jellyStyle={jellyStyle}
                  hudFlash={hudFlash}
                  barText={barText}
                  playing={playing}
                  onExpand={() => {
                    sfx.expand();
                    setIslandState("expanded");
                  }}
                />
              )}

              {islandState === "popup" && (
                <PopupCard
                  zh={zh}
                  popupMsg={popupMsg}
                  onMarkAllRead={() => {
                    sfx.click();
                    setMessages((prev) => prev.map((m) => ({ ...m, unread: false })));
                    setIslandState("collapsed");
                  }}
                  onOpenMessages={openMessages}
                />
              )}

              {islandState === "expanded" && (
                <div className="real-expanded-shell">
                  <IslandHeaderBar
                    zh={zh}
                    tab={tab}
                    liveMood={liveMood}
                    jellyStyle={jellyStyle}
                    unreadCount={unreadCount}
                    onPickTab={pickTab}
                    onCollapse={() => {
                      sfx.collapse();
                      setIslandState("collapsed");
                    }}
                  />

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
                        setMessages((prev) => [replyMessage(clean, zh), ...prev]);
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

          <DesktopFloor
            zh={zh}
            pinnedShot={pinnedShot}
            onStageFile={(file) => {
              sfx.approve();
              setStagedFiles((prev) => (prev.some((f) => f.name === file.name) ? prev : [...prev, file]));
              setIslandState("expanded");
              setTab("shelf");
            }}
            onClosePin={() => setPinnedShot(false)}
          />

          <DesktopTray osMode={osMode} airpodsPct={airpodsPct} />
        </div>
      </div>

      <StudioDockControls
        zh={zh}
        osMode={osMode}
        islandState={islandState}
        pinnedShot={pinnedShot}
        onPickOs={(mode) => { sfx.click(); setOsMode(mode); }}
        onCollapse={() => { sfx.collapse(); setIslandState("collapsed"); }}
        onExpand={() => { sfx.expand(); setIslandState("expanded"); }}
        onPopup={triggerPopupMessage}
        onTogglePin={() => {
          sfx.ping();
          setPinnedShot((v) => !v);
        }}
      />
    </div>
  );
}
