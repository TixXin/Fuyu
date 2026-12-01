import { useState } from "react";
import { Radio, Server, Smartphone, Cpu } from "lucide-react";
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
  const [filter, setFilter] = useState<"all" | "cli" | "ide" | "cloud">("all");
  const [inspectMood, setInspectMood] = useState<JellyMood>("running");

  const visibleHarnesses =
    filter === "all" ? AGENT_HARNESSES : AGENT_HARNESSES.filter((h) => h.category === filter);
  const meta = JELLY_MOOD_META[inspectMood];

  return (
    <section id="agents" className="section">
      <div className="container">
        <div className="section-header">
          <div className="hud-tag">
            <span className="hud-tag-dot" />
            <span>FIG 02 // AI AGENT COMMAND MATRIX</span>
          </div>
          <h2 className="section-title">
            {zh ? "17+ 主流 AI 代理，统一编队巡航" : "17+ AI Agent Harnesses, One Unified Bridge"}
          </h2>
          <p className="section-sub">
            {zh
              ? "不是粗糙的进程轮询，而是深入每家代理的生命周期钩子。本地终端、SSH 远程服务器与手机推送三线联动，哪家在跑、哪家等你批准、哪家出错，全看那只发光的水母。"
              : "Powered by native lifecycle hooks instead of noisy CPU polling. Local terminals, SSH remote hosts, and mobile push stay synchronized through one expressive jellyfish light."}
          </p>
        </div>

        <div className="agent-grid-layout">
          <div className="glass-panel hud-corners agent-matrix-card">
            <div className="panel-top-row">
              <div>
                <div className="mono panel-kicker">TELEMETRY // 17 HARNESSES + OPEN API</div>
                <h3>{zh ? "全栈代理钩子矩阵" : "Native Lifecycle Hook Matrix"}</h3>
              </div>
              <div className="filter-pills mono">
                {(["all", "cli", "ide", "cloud"] as const).map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    className={filter === cat ? "active" : ""}
                    onClick={() => {
                      sfx.click();
                      setFilter(cat);
                    }}
                  >
                    {cat.toUpperCase()}
                  </button>
                ))}
              </div>
            </div>

            <div className="harness-grid">
              {visibleHarnesses.map((h) => (
                <div key={h.id} className="harness-tile">
                  <div className="harness-head">
                    <img src={h.icon} alt={h.name} className="harness-icon" />
                    <strong>{h.name}</strong>
                    <span className="harness-status mono">{h.status}</span>
                  </div>
                  <div className="harness-proto mono">{h.protocol}</div>
                </div>
              ))}
            </div>

            <div className="agent-link-strip">
              <div className="link-node">
                <Cpu size={15} />
                <div>
                  <strong>{zh ? "一键安装钩子" : "One-Click Hooks"}</strong>
                  <span>{zh ? "无侵入写入，保留原配置" : "Non-destructive patching"}</span>
                </div>
              </div>
              <div className="link-node">
                <Server size={15} />
                <div>
                  <strong>{zh ? "SSH 远程隧道" : "SSH Remote Tunnel"}</strong>
                  <span>{zh ? "远程 GPU 节点实时上岛" : "Remote Linux hosts live"}</span>
                </div>
              </div>
              <div className="link-node">
                <Smartphone size={15} />
                <div>
                  <strong>{zh ? "离席手机接管" : "Mobile Remote"}</strong>
                  <span>Telegram · Discord · Bark</span>
                </div>
              </div>
            </div>
          </div>

          <div className="glass-panel jelly-inspector-card">
            <div className="mono panel-kicker">
              <Radio size={12} /> {meta.code}
            </div>
            <h3>{zh ? "浮屿水母状态机" : "Bioluminescent State Machine"}</h3>
            <p className="inspector-sub">
              {zh
                ? "点击状态或画风，实时检视动效并同步至顶部悬浮岛"
                : "Click any mood or pixel style to sync live with the top floating island"}
            </p>

            <div className="inspector-stage" style={{ borderColor: `${meta.color}55` }}>
              <div
                className="inspector-glow"
                style={{ background: `radial-gradient(circle, ${meta.color}38, transparent 70%)` }}
              />
              <JellyfishAvatar mood={inspectMood} styleMode={jellyStyle} size={114} interactive />
              <div className="inspector-readout">
                <strong style={{ color: meta.color }}>{zh ? meta.labelZh : meta.labelEn}</strong>
                <span className="mono">{meta.color}</span>
                <p>{zh ? meta.descZh : meta.descEn}</p>
              </div>
            </div>

            <div className="inspector-mood-grid">
              {MOOD_LIST.map((m) => {
                const info = JELLY_MOOD_META[m];
                return (
                  <button
                    key={m}
                    type="button"
                    className={`mood-select-btn ${inspectMood === m ? "active" : ""}`}
                    onClick={() => {
                      sfx.click();
                      setInspectMood(m);
                      onSyncMood(m);
                    }}
                  >
                    <i style={{ background: info.color }} />
                    <span>{zh ? info.labelZh : info.labelEn}</span>
                  </button>
                );
              })}
            </div>

            <div className="inspector-style-block">
              <span className="mono inspector-block-label">{zh ? "画风切换 · 7 种内置" : "7 BUILT-IN STYLES"}</span>
              <div className="inspector-style-pills">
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

            <div className="inspector-json mono">
              <span className="json-prefix">HOOK //</span>
              <code>{meta.event}</code>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
