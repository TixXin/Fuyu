import { useEffect, useState } from "react";
import { ArrowDown, Download, GitBranch, Terminal, ShieldCheck, Cpu, Layers, Zap } from "lucide-react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import { RELEASE_URLS, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";
import "./HeroStage.css";

interface HeroStageProps {
  lang: Lang;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
  onPokeJelly: () => void;
  onJumpSandbox: () => void;
}

const CYCLE_ZH = [
  "17 家 AI Agent 审批与实时状态灯",
  "同步歌词、频谱与媒体灵动控制",
  "全渠道微信 / QQ / 邮件悬浮消息胶囊",
  "万物皆插件 v3 · Cordis 开源生态",
];

const CYCLE_EN = [
  "17 AI Agents with Live Approval & Status Light",
  "Real-Time Audio Spectrum & Synced Lyrics",
  "Unified WeChat, Telegram, Discord & Mail Pills",
  "Everything-is-a-Plugin v3 powered by Cordis",
];

export function HeroStage({
  lang,
  liveMood,
  jellyStyle,
  onPokeJelly,
  onJumpSandbox,
}: HeroStageProps) {
  const zh = lang === "zh";
  const phrases = zh ? CYCLE_ZH : CYCLE_EN;
  const [phraseIdx, setPhraseIdx] = useState(0);

  useEffect(() => {
    const id = window.setInterval(() => {
      setPhraseIdx((prev) => (prev + 1) % phrases.length);
    }, 3200);
    return () => window.clearInterval(id);
  }, [phrases.length]);

  const metrics = zh
    ? [
        { icon: Cpu, value: "16 MB", label: "闲置本体内存" },
        { icon: Zap, value: "0.1%", label: "Agent 每秒刷新占核" },
        { icon: Terminal, value: "17+", label: "原生 AI 代理支持" },
        { icon: Layers, value: "v3", label: "万物皆插件架构" },
        { icon: ShieldCheck, value: "100%", label: "数据本地 · AGPL 开源" },
      ]
    : [
        { icon: Cpu, value: "16 MB", label: "Idle RAM Footprint" },
        { icon: Zap, value: "0.1%", label: "Agent Poll CPU" },
        { icon: Terminal, value: "17+", label: "AI Harnesses Ready" },
        { icon: Layers, value: "v3", label: "Plugin-First Kernel" },
        { icon: ShieldCheck, value: "100%", label: "Local-First · AGPL" },
      ];

  return (
    <section id="top" className="hero-stage">
      <div className="hero-orbital-aura" aria-hidden="true">
        <div className="hero-ring hero-ring-1" />
        <div className="hero-ring hero-ring-2" />
        <div className="hero-ring hero-ring-3" />
        <div className="hero-beam" />
      </div>

      <div className="container hero-inner">
        <div className="hud-tag">
          <span className="hud-tag-dot" />
          <span>{zh ? "WINDOWS 10/11 · MACOS 15+ · TAURI 2 & RUST" : "WINDOWS 10/11 · MACOS 15+ · TAURI 2 & RUST"}</span>
        </div>

        <div className="hero-emblem-row">
          <button
            type="button"
            className="hero-jelly-beacon"
            onClick={() => {
              sfx.approve();
              onPokeJelly();
            }}
            title={zh ? "戳一下浮屿水母" : "Poke the Fuyu Jellyfish"}
          >
            <span className="hero-jelly-halo" />
            <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={68} interactive />
            <span className="hero-jelly-hint mono">{zh ? "CLICK ME" : "POKE ME"}</span>
          </button>
        </div>

        <h1 className="hero-title">
          {zh ? (
            <>
              一座浮屿，
              <span className="hero-title-glow">收束桌面万象</span>
            </>
          ) : (
            <>
              One Orbital Island.
              <span className="hero-title-glow">Every Desktop Signal.</span>
            </>
          )}
        </h1>

        <p className="hero-lead">
          {zh
            ? "悬停在屏幕顶端的开源灵动岛效率中枢。平时静默隐入微光，需要时丝滑展开——无需频繁切窗，一眼掌控全局。"
            : "A lightweight, open-source floating Dynamic Island anchored to the top of your screen. Quiet when idle, fluid when needed — stay inside deep flow."}
        </p>

        <div className="hero-ticker mono" aria-live="polite">
          <span className="hero-ticker-prefix">SYS.STREAM //</span>
          <span key={phraseIdx} className="hero-ticker-text">
            {phrases[phraseIdx]}
          </span>
        </div>

        <div className="hero-cta-row">
          <button
            type="button"
            className="btn btn-primary hero-cta-main"
            onClick={() => {
              sfx.expand();
              onJumpSandbox();
            }}
          >
            <span>{zh ? "立即在线体验浮屿" : "Try Live Island Sandbox"}</span>
            <ArrowDown size={16} />
          </button>

          <a
            href={RELEASE_URLS.windows}
            target="_blank"
            rel="noreferrer"
            className="btn btn-cyber"
            onClick={() => sfx.click()}
          >
            <Download size={15} />
            <span>{zh ? "Windows 下载" : "Windows x64"}</span>
          </a>

          <a
            href={RELEASE_URLS.macos}
            target="_blank"
            rel="noreferrer"
            className="btn btn-cyber"
            onClick={() => sfx.click()}
          >
            <Download size={15} />
            <span>{zh ? "macOS 下载" : "macOS Silicon"}</span>
          </a>

          <a
            href={RELEASE_URLS.github}
            target="_blank"
            rel="noreferrer"
            className="btn btn-ghost"
            onClick={() => sfx.click()}
          >
            <GitBranch size={15} />
            <span>GitHub</span>
          </a>
        </div>

        <div className="hero-telemetry-grid">
          {metrics.map((m) => {
            const Icon = m.icon;
            return (
              <div key={m.label} className="telemetry-cell glass-panel">
                <div className="telemetry-top">
                  <Icon size={15} className="telemetry-icon" />
                  <span className="telemetry-val mono">{m.value}</span>
                </div>
                <span className="telemetry-label">{m.label}</span>
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
