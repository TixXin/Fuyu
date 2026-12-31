import { useEffect, useState } from "react";
import { ArrowUpRight, Check, Copy, RotateCcw, Sparkles } from "lucide-react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import type { JellyMood, JellyStyle, Lang } from "../data/siteData";
import { getSiteUrl } from "../utils/sitePrefs";
import { sfx } from "../utils/sfx";
import "./AiPluginSkillSection.css";

interface AiPluginSkillSectionProps {
  lang: Lang;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
}

interface SkillDemoPreset {
  id: string;
  labelZh: string;
  labelEn: string;
  folder: string;
  promptZh: string;
  promptEn: string;
  stepsZh: string[];
  stepsEn: string[];
  doneZh: string;
  doneEn: string;
  previewTitleZh: string;
  previewTitleEn: string;
  previewValZh: string;
  previewValEn: string;
}

const SKILL_PRESETS: SkillDemoPreset[] = [
  {
    id: "weather",
    labelZh: "天气预报",
    labelEn: "Weather",
    folder: "weather",
    promptZh: "照 fuyu.tix.xin/zh/docs 做一个插件：岛上显示今天的天气，点开看未来三天。",
    promptEn: "Follow fuyu.tix.xin/docs to build a plugin: show today's weather on the bar and a 3-day forecast inside.",
    stepsZh: [
      "读文档：清单和安装包、服务与插槽、命令行",
      "npm create fuyu-plugin@latest weather",
      "写 src/island.tsx：折叠条和岛上页面两个插槽",
      "在 package.json 的 fuyu.network 声明天气接口域名",
      "npx fuyu-plugin check · 0 个错误",
    ],
    stepsEn: [
      "Read docs: manifest, services, island slots & CLI",
      "npm create fuyu-plugin@latest weather",
      "Write src/island.tsx for bar pill + panel slots",
      "Declare weather API domain under fuyu.network",
      "npx fuyu-plugin check · 0 errors",
    ],
    doneZh: "好了。浮屿开着的话，运行 npx fuyu-plugin dev 就能立刻在岛上看到它。",
    doneEn: "Done. Run npx fuyu-plugin dev while Fuyu is open to preview it live on your island.",
    previewTitleZh: "天气",
    previewTitleEn: "Weather",
    previewValZh: "18°C 多云 · 明后两天晴 22°C",
    previewValEn: "18°C Cloudy · Clear 22°C next 2 days",
  },
  {
    id: "parcel",
    labelZh: "快递追踪",
    labelEn: "Parcel Tracker",
    folder: "parcel-watch",
    promptZh: "照插件文档帮我写个快递插件：收起条显示最近一件物流，派送中弹提醒。",
    promptEn: "Build a parcel tracker plugin: show the latest shipment on the bar and notify when out for delivery.",
    stepsZh: [
      "读文档：收起条芯片、通知服务与本地存储接口",
      "npm create fuyu-plugin@latest parcel-watch",
      "写宿主轮询任务与 src/island.tsx 物流时间线",
      "在 fuyu.network 声明查询接口域名并加错误降级",
      "npx fuyu-plugin check · 通过规范检查",
    ],
    stepsEn: [
      "Read docs: bar chip, notifications & local storage API",
      "npm create fuyu-plugin@latest parcel-watch",
      "Implement host poller + timeline UI in src/island.tsx",
      "Declare courier API domain with offline fallback",
      "npx fuyu-plugin check · all checks passed",
    ],
    doneZh: "已完成。运行 npx fuyu-plugin dev，拖进单号就能在顶部收起条盯物流。",
    doneEn: "Ready. Run npx fuyu-plugin dev and track deliveries right on the top bar.",
    previewTitleZh: "快递",
    previewTitleEn: "Parcel",
    previewValZh: "顺丰 · 正在派送，预计 14:30 送达",
    previewValEn: "DHL · Out for delivery · ETA 14:30",
  },
  {
    id: "server",
    labelZh: "GPU 节点状态",
    labelEn: "GPU Node Pulse",
    folder: "gpu-pulse",
    promptZh: "写个插件监控我两台远程 Linux 机器的显存占用，超过 90% 在收起条变色。",
    promptEn: "Monitor VRAM usage across two Linux hosts and tint the collapsed bar above 90%.",
    stepsZh: [
      "读文档：Node 宿主进程能力、设置面板表单与主题色",
      "npm create fuyu-plugin@latest gpu-pulse",
      "在宿主里接入 SSH 指标采集，写岛上显存卡片",
      "配置收起条阈值告警颜色与刷新间隔设置项",
      "npx fuyu-plugin check · 无告警",
    ],
    stepsEn: [
      "Read docs: Node host capabilities, settings form & accents",
      "npm create fuyu-plugin@latest gpu-pulse",
      "Collect SSH GPU metrics in host + render VRAM cards",
      "Wire collapsed bar warning tint & poll interval setting",
      "npx fuyu-plugin check · clean",
    ],
    doneZh: "写好了。本地可直接 npx fuyu-plugin pack 打包，或提交源码到插件市场。",
    doneEn: "Built. Package locally with npx fuyu-plugin pack or submit source to the marketplace.",
    previewTitleZh: "GPU-02",
    previewTitleEn: "GPU-02",
    previewValZh: "H100 × 4 · VRAM 68% · 49°C",
    previewValEn: "H100 × 4 · VRAM 68% · 49°C",
  },
];

export function AiPluginSkillSection({ lang, liveMood, jellyStyle }: AiPluginSkillSectionProps) {
  const zh = lang === "zh";
  const [presetIdx, setPresetIdx] = useState(0);
  const [revealed, setRevealed] = useState(5);
  const [copiedStep, setCopiedStep] = useState<string | null>(null);

  const preset = SKILL_PRESETS[presetIdx];
  const steps = zh ? preset.stepsZh : preset.stepsEn;

  useEffect(() => {
    if (revealed >= steps.length) return;
    const timer = window.setTimeout(() => {
      setRevealed((r) => r + 1);
    }, 460);
    return () => window.clearTimeout(timer);
  }, [revealed, steps.length, presetIdx]);

  const selectPreset = (idx: number) => {
    sfx.click();
    setPresetIdx(idx);
    setRevealed(0);
  };

  const copyCommand = (id: string, cmd: string) => {
    sfx.approve();
    setCopiedStep(id);
    if (navigator.clipboard) {
      void navigator.clipboard.writeText(cmd).catch(() => {});
    }
    window.setTimeout(() => setCopiedStep((cur) => (cur === id ? null : cur)), 1600);
  };

  const workflowSteps = [
    {
      num: "01",
      titleZh: "新建一个插件项目",
      titleEn: "Scaffold a plugin project",
      cmd: `npm create fuyu-plugin@latest ${preset.folder}`,
      noteZh: "TypeScript + React，自带岛上页面、设置区与 ESLint 规则",
      noteEn: "TypeScript + React template with island page, settings & ESLint",
    },
    {
      num: "02",
      titleZh: "在目录里打开 AI 编程助手",
      titleEn: "Open your AI coding agent",
      cmd: "claude",
      noteZh: "Claude Code、Codex、Cursor 均可；让它先读一遍插件开发文档",
      noteEn: "Claude Code, Codex or Cursor — point it to the plugin docs",
    },
    {
      num: "03",
      titleZh: "热加载进正在运行的浮屿",
      titleEn: "Hot-reload into running Fuyu",
      cmd: "npx fuyu-plugin dev",
      noteZh: "改完代码自动重新构建，屏幕顶上的岛立刻看到效果",
      noteEn: "Auto-rebuilds on save and updates live on your desktop island",
    },
  ];

  const isDone = revealed >= steps.length;

  return (
    <section id="ai-plugin" className="chapter">
      <div className="container">
        <div className="skill-grid">
          <div className="skill-copy">
            <span className="chapter-eyebrow">{zh ? "AI 写插件 · 零门槛 DIY" : "AI-Authored Plugins"}</span>
            <h2 className="chapter-title">
              {zh ? (
                <>
                  说一句想要什么，
                  <br />
                  <span className="chapter-title-muted">AI 照着文档写插件。</span>
                </>
              ) : (
                <>
                  Describe what you want.
                  <br />
                  <span className="chapter-title-muted">Let AI write the plugin.</span>
                </>
              )}
            </h2>
            <p className="chapter-lead">
              {zh
                ? "插件就是一个标准 TypeScript 项目，清单就是 package.json。让 Claude Code 或 Codex 先读插件文档，它就能照着写界面、接服务、本地联调并自查。"
                : "Every plugin is just a standard TypeScript project with a package.json manifest. Point Claude Code or Codex to the docs and watch it scaffold, wire, and verify."}
            </p>

            <div className="skill-steps">
              {workflowSteps.map((s) => (
                <div key={s.num} className="skill-step-card">
                  <div className="skill-step-head">
                    <span className="mono skill-step-num">{s.num}</span>
                    <strong>{zh ? s.titleZh : s.titleEn}</strong>
                  </div>
                  <div className="skill-step-cmd mono">
                    <code>$ {s.cmd}</code>
                    <button
                      type="button"
                      onClick={() => copyCommand(s.num, s.cmd)}
                      aria-label="Copy command"
                    >
                      {copiedStep === s.num ? <Check size={13} /> : <Copy size={13} />}
                    </button>
                  </div>
                  <p>{zh ? s.noteZh : s.noteEn}</p>
                </div>
              ))}
            </div>

            <div className="skill-facts">
              <span>{zh ? "清单：package.json 声明服务与联网域名" : "Manifest: services & domains in package.json"}</span>
              <span>{zh ? "CLI：dev 联调 · check 自查 · pack 打包 · sign 签名" : "CLI: dev · check · pack · sign"}</span>
              <span>{zh ? "上架：源码构建 · 三档审核 · 3 天更新冷静期" : "Market: source-built · audited · 3-day cooldown"}</span>
            </div>

            <a
              href={getSiteUrl(lang, "/docs/")}
              target="_blank"
              rel="noreferrer"
              className="btn btn-outline btn-sm skill-docs-btn"
              onClick={() => sfx.click()}
            >
              <span>{zh ? "阅读完整插件开发文档" : "Read Plugin Docs"}</span>
              <ArrowUpRight size={14} />
            </a>
          </div>

          <div className="skill-demo-panel">
            <div className="skill-demo-tabs">
              {SKILL_PRESETS.map((p, idx) => (
                <button
                  key={p.id}
                  type="button"
                  className={presetIdx === idx ? "active" : ""}
                  onClick={() => selectPreset(idx)}
                >
                  <Sparkles size={12} />
                  <span>{zh ? p.labelZh : p.labelEn}</span>
                </button>
              ))}
              <button
                type="button"
                className="skill-replay-btn"
                onClick={() => {
                  sfx.click();
                  setRevealed(0);
                }}
                title={zh ? "重放过程" : "Replay"}
              >
                <RotateCcw size={12} />
              </button>
            </div>

            <div className="skill-term">
              <div className="skill-term-bar mono">
                <span>Claude Code · ~/plugins/{preset.folder}</span>
                <span>{isDone ? "READY" : "BUILDING…"}</span>
              </div>

              <div className="skill-prompt-bubble">
                <span className="mono">YOU</span>
                <p>{zh ? preset.promptZh : preset.promptEn}</p>
              </div>

              <ul className="skill-trace mono">
                {steps.slice(0, revealed).map((step) => (
                  <li key={step}>
                    <i>●</i>
                    <span>{step}</span>
                  </li>
                ))}
              </ul>

              {isDone && (
                <div className="skill-done-note">
                  <Check size={14} />
                  <span>{zh ? preset.doneZh : preset.doneEn}</span>
                </div>
              )}
            </div>

            <div className={`skill-result-stage ${isDone ? "is-ready" : ""}`}>
              <span className="mono skill-result-kicker">
                {zh ? "npx fuyu-plugin dev · 实时上岛预览" : "npx fuyu-plugin dev · Live Island Preview"}
              </span>
              <div className="skill-result-pill">
                <JellyfishAvatar mood={isDone ? "completed" : liveMood} styleMode={jellyStyle} size={22} trackCursor={false} />
                <strong>{zh ? preset.previewTitleZh : preset.previewTitleEn}</strong>
                <span className="skill-pill-sep">·</span>
                <span className="mono">{zh ? preset.previewValZh : preset.previewValEn}</span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
