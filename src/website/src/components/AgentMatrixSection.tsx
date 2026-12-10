import { useState } from "react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import {
  AGENT_HARNESSES,
  JELLY_MOOD_META,
  JELLY_STYLE_LIST,
  type AgentHarness,
  type JellyMood,
  type JellyStyle,
  type Lang,
} from "../data/siteData";
import { sfx } from "../utils/sfx";

interface AgentMatrixSectionProps {
  lang: Lang;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
  onSyncMood: (mood: JellyMood) => void;
}

const MOOD_LIST: JellyMood[] = [
  "idle",
  "running",
  "waiting",
  "compacting",
  "completed",
  "failed",
  "stale",
];

export function AgentMatrixSection({
  lang,
  jellyStyle,
  onChangeJellyStyle,
  onSyncMood,
}: AgentMatrixSectionProps) {
  const zh = lang === "zh";
  const [inspectMood, setInspectMood] = useState<JellyMood>("running");
  const [selectedAgent, setSelectedAgent] = useState<AgentHarness | null>(null);
  const meta = JELLY_MOOD_META[inspectMood];

  const rowA = AGENT_HARNESSES.slice(0, 9);
  const rowB = AGENT_HARNESSES.slice(9);

  const eventTrace = selectedAgent
    ? `{"agent":"${selectedAgent.id}","protocol":"${selectedAgent.protocol}","phase":"${inspectMood}"}`
    : meta.event;

  const handleSelectAgent = (agent: AgentHarness) => {
    sfx.click();
    setSelectedAgent(agent);
    setInspectMood("running");
    onSyncMood("running");
  };

  return (
    <section id="agents" className="chapter">
      <div className="container">
        <div className="agent-editorial-split">
          <div className="agent-copy-col">
            <span className="chapter-eyebrow">{zh ? "AI Agent 协同" : "AI Agent Orchestration"}</span>
            <h2 className="chapter-title">
              {zh ? (
                <>
                  17 家主流代理，
                  <br />
                  <span className="chapter-title-muted">抬头即见状态。</span>
                </>
              ) : (
                <>
                  17 AI agents.
                  <br />
                  <span className="chapter-title-muted">One glance up top.</span>
                </>
              )}
            </h2>
            <p className="chapter-lead">
              {zh
                ? "不做粗糙的进程轮询，而是直接接入每家代理的生命周期钩子。哪家在跑、哪家等你批准、哪家出错，屏幕顶边那只水母会用颜色和动作安静告诉你。"
                : "Wired directly into native lifecycle hooks instead of noisy process polling. One expressive jellyfish tells you who is running, waiting, or finished."}
            </p>

            <div className="agent-spec-list">
              <div className="agent-spec-row">
                <strong>{zh ? "一键无侵入安装钩子" : "Non-destructive hook setup"}</strong>
                <span>{zh ? "自动识别本机已装代理，保留原有配置，随时干净移除" : "Auto-detects installed tools, preserves existing config"}</span>
              </div>
              <div className="agent-spec-row">
                <strong>{zh ? "额度光环与一键直达终端" : "Usage rings & instant terminal jump"}</strong>
                <span>{zh ? "5 小时 / 7 天用量环一眼可读，点会话直达对应终端或 VS Code 标签页" : "5h / 7d usage rings at a glance, click any session to focus its terminal tab"}</span>
              </div>
              <div className="agent-spec-row">
                <strong>{zh ? "SSH 远程主机隧道" : "SSH remote host tunnels"}</strong>
                <span>{zh ? "远程 Linux GPU 节点任务同样实时上岛，支持多会话并发盯防" : "Mirror remote Linux GPU sessions straight to the island"}</span>
              </div>
              <div className="agent-spec-row">
                <strong>{zh ? "离席手机审批与续聊" : "Mobile push & remote reply"}</strong>
                <span>Telegram · Discord · Feishu · iPhone Bark</span>
              </div>
            </div>
          </div>

          <div className="jelly-sculpt-stage">
            <div className="jelly-sculpt-canvas">
              <div
                className="jelly-sculpt-light"
                style={{ background: `radial-gradient(circle, ${meta.color}30 0%, transparent 68%)` }}
              />
              <JellyfishAvatar mood={inspectMood} styleMode={jellyStyle} size={136} interactive />
              <div className="jelly-sculpt-caption">
                <strong style={{ color: meta.color }}>
                  {selectedAgent ? `${selectedAgent.name} · ` : ""}
                  {zh ? meta.labelZh : meta.labelEn}
                </strong>
                <p>{zh ? meta.descZh : meta.descEn}</p>
              </div>
              <code className="jelly-event-trace mono">{eventTrace}</code>
            </div>

            <div className="jelly-sculpt-controls">
              <div className="sculpt-row">
                <span className="sculpt-label">{zh ? "状态" : "Phase"}</span>
                <div className="sculpt-pills">
                  {MOOD_LIST.map((m) => (
                    <button
                      key={m}
                      type="button"
                      className={inspectMood === m ? "active" : ""}
                      onClick={() => {
                        sfx.click();
                        setSelectedAgent(null);
                        setInspectMood(m);
                        onSyncMood(m);
                      }}
                    >
                      <i style={{ background: JELLY_MOOD_META[m].color }} />
                      {zh ? JELLY_MOOD_META[m].labelZh : JELLY_MOOD_META[m].labelEn}
                    </button>
                  ))}
                </div>
              </div>

              <div className="sculpt-row">
                <span className="sculpt-label">{zh ? "画风" : "Style"}</span>
                <div className="sculpt-pills">
                  {JELLY_STYLE_LIST.map((st) => (
                    <button
                      key={st.id}
                      type="button"
                      className={jellyStyle === st.id ? "active" : ""}
                      onClick={() => {
                        sfx.click();
                        onChangeJellyStyle(st.id);
                      }}
                    >
                      {zh ? st.labelZh : st.labelEn}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </div>
        </div>

        <div className="agent-marquee-hint">
          <span>{zh ? "点击任意代理卡片，在上方实时查看其生命周期钩子回报" : "Click any agent chip to preview its native lifecycle hook payload above"}</span>
        </div>

        <div className="agent-marquee-wrap" aria-label="Supported AI Harnesses">
          <div className="agent-marquee-track track-left">
            {[...rowA, ...rowA].map((h, idx) => (
              <button
                key={`${h.id}-${idx}`}
                type="button"
                className={`marquee-chip marquee-chip-btn ${selectedAgent?.id === h.id ? "active" : ""}`}
                onClick={() => handleSelectAgent(h)}
              >
                <img src={h.icon} alt={h.name} />
                <span>{h.name}</span>
                <em className="mono">{h.protocol}</em>
              </button>
            ))}
          </div>
          <div className="agent-marquee-track track-right">
            {[...rowB, ...rowB].map((h, idx) => (
              <button
                key={`${h.id}-${idx}`}
                type="button"
                className={`marquee-chip marquee-chip-btn ${selectedAgent?.id === h.id ? "active" : ""}`}
                onClick={() => handleSelectAgent(h)}
              >
                <img src={h.icon} alt={h.name} />
                <span>{h.name}</span>
                <em className="mono">{h.protocol}</em>
              </button>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
