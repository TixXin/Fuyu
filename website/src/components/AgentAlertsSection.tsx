import { useEffect, useRef, useState } from "react";
import { Play, RotateCcw, Square, Volume2, Smartphone, Moon, Sliders, Terminal } from "lucide-react";
import startWav from "@sounds/start.wav";
import ackWav from "@sounds/ack.wav";
import questionWav from "@sounds/question.wav";
import approvalWav from "@sounds/approval.wav";
import compactWav from "@sounds/compact.wav";
import completeWav from "@sounds/complete.wav";
import errorWav from "@sounds/error.wav";
import idleWav from "@sounds/idle.wav";
import quotaLowWav from "@sounds/quotaLow.wav";
import quotaResetWav from "@sounds/quotaReset.wav";
import { JellyfishAvatar } from "./JellyfishAvatar";
import type { JellyMood, JellyStyle, Lang } from "../data/siteData";
import "./AgentAlertsSection.css";

interface AgentAlertsSectionProps {
  lang: Lang;
  jellyStyle: JellyStyle;
  onSyncMood: (mood: JellyMood) => void;
}

type SoundKey =
  | "start"
  | "complete"
  | "error"
  | "approval"
  | "question"
  | "ack"
  | "compact"
  | "idle"
  | "quotaLow"
  | "quotaReset";

interface SoundCue {
  id: SoundKey;
  src: string;
  labelZh: string;
  labelEn: string;
  color: string;
  mood: JellyMood;
}

const SOUND_CUES: SoundCue[] = [
  { id: "start", src: startWav, labelZh: "会话开始", labelEn: "Session Start", color: "#6DB6F4", mood: "running" },
  { id: "ack", src: ackWav, labelZh: "发出消息", labelEn: "Prompt Sent", color: "#8FD3FF", mood: "running" },
  { id: "question", src: questionWav, labelZh: "需要回答", labelEn: "Needs Answer", color: "#FFCD3C", mood: "waiting" },
  { id: "approval", src: approvalWav, labelZh: "需要审批", labelEn: "Needs Approval", color: "#F59E0B", mood: "waiting" },
  { id: "compact", src: compactWav, labelZh: "上下文快满", labelEn: "Compacting", color: "#60A5FA", mood: "compacting" },
  { id: "complete", src: completeWav, labelZh: "任务完成", labelEn: "Completed", color: "#5ED69E", mood: "completed" },
  { id: "error", src: errorWav, labelZh: "任务出错", labelEn: "Error", color: "#F2554C", mood: "failed" },
  { id: "idle", src: idleWav, labelZh: "闲置等你", labelEn: "Idle Reminder", color: "#A9ADB8", mood: "stale" },
  { id: "quotaLow", src: quotaLowWav, labelZh: "额度快用完", labelEn: "Quota Low", color: "#FB923C", mood: "waiting" },
  { id: "quotaReset", src: quotaResetWav, labelZh: "额度已刷新", labelEn: "Quota Reset", color: "#34D399", mood: "completed" },
];

interface ScriptBeat {
  delayMs: number;
  cue: SoundKey;
  kind: "cmd" | "info" | "ask" | "ok";
  textZh: string;
  textEn: string;
  pillZh: string;
  pillEn: string;
}

const SESSION_SCRIPT: ScriptBeat[] = [
  {
    delayMs: 250,
    cue: "start",
    kind: "info",
    textZh: "会话已接入 · Claude Code (fuyu-website)",
    textEn: "Session attached · Claude Code (fuyu-website)",
    pillZh: "会话已启动",
    pillEn: "Session started",
  },
  {
    delayMs: 1150,
    cue: "ack",
    kind: "cmd",
    textZh: "你：给官网补上拇指琴提示音试听，并跑通构建",
    textEn: "You: Add kalimba alert previews and verify build",
    pillZh: "已收到指令，开始修改",
    pillEn: "Prompt received, editing",
  },
  {
    delayMs: 1450,
    cue: "question",
    kind: "ask",
    textZh: "Claude：默认开启声音试听，还是等用户点一次再播？",
    textEn: "Claude: Autoplay chimes or wait for a user click?",
    pillZh: "等你回答一个问题",
    pillEn: "Waiting for your reply",
  },
  {
    delayMs: 1550,
    cue: "approval",
    kind: "ask",
    textZh: "请求执行 Bash · pnpm --dir website build",
    textEn: "Approval needed · pnpm --dir website build",
    pillZh: "请求审批 · Bash",
    pillEn: "Approval · Bash",
  },
  {
    delayMs: 1500,
    cue: "compact",
    kind: "info",
    textZh: "上下文达到 82%，自动整理压缩历史对话…",
    textEn: "Context at 82%, compacting conversation history…",
    pillZh: "正在压缩上下文",
    pillEn: "Compacting context",
  },
  {
    delayMs: 1500,
    cue: "complete",
    kind: "ok",
    textZh: "✓ 构建通过，10 条内置音效已挂载完毕",
    textEn: "✓ Build succeeded, all 10 chimes wired cleanly",
    pillZh: "任务完成",
    pillEn: "Task completed",
  },
];

export function AgentAlertsSection({ lang, jellyStyle, onSyncMood }: AgentAlertsSectionProps) {
  const zh = lang === "zh";
  const [ringingId, setRingingId] = useState<SoundKey | null>(null);
  const [activeMood, setActiveMood] = useState<JellyMood>("idle");
  const [pillCopy, setPillCopy] = useState<{ zh: string; en: string } | null>(null);
  const [playing, setPlaying] = useState(false);
  const [visibleBeats, setVisibleBeats] = useState<number>(3);
  const audioMapRef = useRef<Map<SoundKey, HTMLAudioElement>>(new Map());
  const timersRef = useRef<number[]>([]);
  const ringTimerRef = useRef<number | null>(null);

  const clearTimers = () => {
    for (const t of timersRef.current) window.clearTimeout(t);
    timersRef.current = [];
  };

  useEffect(() => {
    return () => {
      clearTimers();
      if (ringTimerRef.current) window.clearTimeout(ringTimerRef.current);
    };
  }, []);

  const playCue = (key: SoundKey, customPill?: { zh: string; en: string }) => {
    const cue = SOUND_CUES.find((c) => c.id === key);
    if (!cue) return;

    setRingingId(null);
    window.requestAnimationFrame(() => setRingingId(key));
    if (ringTimerRef.current) window.clearTimeout(ringTimerRef.current);
    ringTimerRef.current = window.setTimeout(() => setRingingId(null), 1150);

    setActiveMood(cue.mood);
    onSyncMood(cue.mood);
    setPillCopy(customPill || { zh: cue.labelZh, en: cue.labelEn });

    let audio = audioMapRef.current.get(key);
    if (!audio) {
      audio = new Audio(cue.src);
      audio.volume = 0.72;
      audioMapRef.current.set(key, audio);
    }
    audio.currentTime = 0;
    void audio.play().catch(() => {});
  };

  const stopSession = () => {
    clearTimers();
    setPlaying(false);
  };

  const startSession = () => {
    clearTimers();
    setPlaying(true);
    setVisibleBeats(0);

    let elapsed = 0;
    SESSION_SCRIPT.forEach((beat, idx) => {
      elapsed += beat.delayMs;
      const timer = window.setTimeout(() => {
        setVisibleBeats(idx + 1);
        playCue(beat.cue, { zh: beat.pillZh, en: beat.pillEn });
        if (idx === SESSION_SCRIPT.length - 1) {
          const endTimer = window.setTimeout(() => setPlaying(false), 900);
          timersRef.current.push(endTimer);
        }
      }, elapsed);
      timersRef.current.push(timer);
    });
  };

  const activeCue = SOUND_CUES.find((c) => c.id === ringingId);
  const shownPill = pillCopy
    ? zh
      ? pillCopy.zh
      : pillCopy.en
    : zh
      ? "点击任意事件，听一下真实拇指琴提示音"
      : "Tap any event to preview its thumb-piano chime";

  return (
    <section id="alerts" className="chapter">
      <div className="container">
        <div className="alerts-grid">
          <div className="alerts-copy">
            <span className="chapter-eyebrow">{zh ? "声学状态反馈 · 拇指琴" : "Acoustic Feedback · Thumb Piano"}</span>
            <h2 className="chapter-title">
              {zh ? (
                <>
                  不看屏幕，
                  <br />
                  <span className="chapter-title-muted">也听得出它在干嘛。</span>
                </>
              ) : (
                <>
                  Hear what it needs,
                  <br />
                  <span className="chapter-title-muted">without looking up.</span>
                </>
              )}
            </h2>
            <p className="chapter-lead">
              {zh
                ? "十种语义声音，一件事一种：开始、提问、要审批、出错、完成、额度提醒……全部由浮屿内置的拇指琴声库合成，听一下就知道该不该切回来。"
                : "Ten distinct thumb-piano chimes mapped to agent lifecycle moments — start, question, approval, compacting, done, or error."}
            </p>

            <div className="alerts-pad-header">
              <span>{zh ? "点一下单独试听（内置真实音效）" : "Tap any cue to audition"}</span>
              <span className="mono">
                <Volume2 size={12} /> {activeCue ? (zh ? activeCue.labelZh : activeCue.labelEn) : "10 WAV"}
              </span>
            </div>

            <div className="alerts-pads" role="group" aria-label="Agent alert sounds">
              {SOUND_CUES.map((cue) => (
                <button
                  key={cue.id}
                  type="button"
                  className={`alert-pad ${ringingId === cue.id ? "ringing" : ""}`}
                  onClick={() => playCue(cue.id)}
                >
                  <i className="alert-pad-dot" style={{ background: cue.color }} />
                  <span>{zh ? cue.labelZh : cue.labelEn}</span>
                  <span className="alert-pad-wave" aria-hidden="true">
                    <b /><b /><b />
                  </span>
                </button>
              ))}
            </div>
          </div>

          <div className="alerts-stage">
            <div className="alerts-stage-top">
              <div className="alerts-mini-island">
                <JellyfishAvatar mood={activeMood} styleMode={jellyStyle} size={22} trackCursor={false} />
                <span className="alerts-mini-text">{shownPill}</span>
              </div>

              <div className="alerts-stage-actions">
                {playing ? (
                  <button type="button" className="btn btn-outline btn-sm" onClick={stopSession}>
                    <Square size={12} />
                    <span>{zh ? "停止" : "Stop"}</span>
                  </button>
                ) : (
                  <button type="button" className="btn btn-solid btn-sm" onClick={startSession}>
                    {visibleBeats === SESSION_SCRIPT.length ? <RotateCcw size={13} /> : <Play size={13} />}
                    <span>
                      {visibleBeats === SESSION_SCRIPT.length
                        ? zh ? "重放一遍" : "Replay"
                        : zh ? "开声音走一遍开发过程" : "Play Live Session"}
                    </span>
                  </button>
                )}
              </div>
            </div>

            <div className="alerts-terminal">
              <div className="alerts-term-head mono">
                <span>Claude Code · ~/fuyu-website</span>
                <span>{playing ? (zh ? "正在回放…" : "Playing…") : (zh ? "真实音效联动" : "Synced Audio")}</span>
              </div>
              <ul className="alerts-log mono">
                {SESSION_SCRIPT.slice(0, Math.max(1, visibleBeats)).map((beat, idx) => {
                  const cue = SOUND_CUES.find((c) => c.id === beat.cue);
                  const isLatest = idx === visibleBeats - 1;
                  return (
                    <li key={beat.cue} className={`alog-row alog-${beat.kind} ${isLatest ? "is-latest" : ""}`}>
                      <button
                        type="button"
                        className="alog-cue-tag"
                        style={{ color: cue?.color }}
                        onClick={() => playCue(beat.cue, { zh: beat.pillZh, en: beat.pillEn })}
                        title={zh ? "重听这一声" : "Replay cue"}
                      >
                        ♪ {zh ? cue?.labelZh : cue?.labelEn}
                      </button>
                      <span>{zh ? beat.textZh : beat.textEn}</span>
                    </li>
                  );
                })}
              </ul>
            </div>

            <div className="alerts-caps">
              <div className="alert-cap-item">
                <Moon size={14} />
                <span>{zh ? "勿扰时段自动静默" : "Quiet hours DND"}</span>
              </div>
              <div className="alert-cap-item">
                <Terminal size={14} />
                <span>{zh ? "终端在前台时可不响" : "Mute when terminal focused"}</span>
              </div>
              <div className="alert-cap-item">
                <Sliders size={14} />
                <span>{zh ? "支持导入自定义音效包" : "Custom sound packs"}</span>
              </div>
              <div className="alert-cap-item">
                <Smartphone size={14} />
                <span>{zh ? "锁屏推手机（Bark / TG / Discord / 飞书）并远程回复" : "Mobile push & remote reply when locked"}</span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
