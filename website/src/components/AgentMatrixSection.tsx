import { useState } from "react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import {
  AGENT_HARNESSES,
  JELLY_MOOD_META,
  JELLY_STYLE_LIST,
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
  const meta = JELLY_MOOD_META[inspectMood];

  const rowA = AGENT_HARNESSES.slice(0, 9);
  const rowB = AGENT_HARNESSES.slice(9);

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
                <span>{zh ? "自动识别本机已装代理，保留原有配置" : "Auto-detects installed tools, preserves existing config"}</span>
              </div>
              <div className="agent-spec-row">
                <strong>{zh ? "SSH 远程主机隧道" : "SSH remote host tunnels"}</strong>
                <span>{zh ? "远程 Linux GPU 节点任务同样实时上岛" : "Mirror remote Linux GPU sessions straight to the island"}</span>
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
                <strong style={{ color: meta.color }}>{zh ? meta.labelZh : meta.labelEn}</strong>
                <p>{zh ? meta.descZh : meta.descEn}</p>
              </div>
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

        <div className="agent-marquee-wrap" aria-label="Supported AI Harnesses">
          <div className="agent-marquee-track track-left">
            {[...rowA, ...rowA].map((h, idx) => (
              <div key={`${h.id}-${idx}`} className="marquee-chip">
                <img src={h.icon} alt={h.name} />
                <span>{h.name}</span>
                <em className="mono">{h.protocol}</em>
              </div>
            ))}
          </div>
          <div className="agent-marquee-track track-right">
            {[...rowB, ...rowB].map((h, idx) => (
              <div key={`${h.id}-${idx}`} className="marquee-chip">
                <img src={h.icon} alt={h.name} />
                <span>{h.name}</span>
                <em className="mono">{h.protocol}</em>
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
