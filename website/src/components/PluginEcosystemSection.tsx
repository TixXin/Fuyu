import { useState } from "react";
import { Blocks, Copy, Check, ArrowUpRight, Layers, ShieldCheck, Cpu, Sparkles } from "lucide-react";
import { OFFICIAL_PLUGINS, RELEASE_URLS, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface PluginEcosystemSectionProps {
  lang: Lang;
}

export function PluginEcosystemSection({ lang }: PluginEcosystemSectionProps) {
  const zh = lang === "zh";
  const [cat, setCat] = useState<"all" | "productivity" | "system" | "dev" | "media">("all");
  const [copiedCmd, setCopiedCmd] = useState(false);
  const [selectedId, setSelectedId] = useState(OFFICIAL_PLUGINS[0].id);

  const visible = cat === "all" ? OFFICIAL_PLUGINS : OFFICIAL_PLUGINS.filter((p) => p.category === cat);
  const selectedPlugin = OFFICIAL_PLUGINS.find((p) => p.id === selectedId) ?? OFFICIAL_PLUGINS[0];

  const copyScaffold = () => {
    sfx.approve();
    setCopiedCmd(true);
    if (navigator.clipboard) {
      void navigator.clipboard.writeText("npm create fuyu-plugin@latest").catch(() => {});
    }
    window.setTimeout(() => setCopiedCmd(false), 1800);
  };

  return (
    <section id="plugins" className="section">
      <div className="container">
        <div className="section-header">
          <div className="hud-tag">
            <span className="hud-tag-dot" />
            <span>FIG 04 // EVERYTHING IS A PLUGIN · V3</span>
          </div>
          <h2 className="section-title">
            {zh ? "万物皆插件，岛上生态由你定义" : "Everything Is a Plugin. Powered by Cordis v3."}
          </h2>
          <p className="section-sub">
            {zh
              ? "底层基于独立开源的 tauri-cordis（MIT）：后台跑在隔离的 Node 宿主进程，界面用 React 挂载进岛屿插槽，市场坚持源码构建、逐版审核与冷静期。"
              : "Built on open-source tauri-cordis (MIT). Background services run in an isolated Node host while React slots render directly onto the island — verified from source on every release."}
          </p>
        </div>

        <div className="plugin-arch-banner glass-panel hud-corners">
          <div className="arch-flow">
            <div className="arch-node">
              <Cpu size={18} />
              <div>
                <strong className="mono">Rust / Tauri 2 Kernel</strong>
                <span>{zh ? "系统事件、权限边界与原生窗口调度" : "OS events, permissions & native surfaces"}</span>
              </div>
            </div>
            <span className="arch-arrow mono">⇄ IPC</span>
            <div className="arch-node arch-node-mid">
              <Layers size={18} />
              <div>
                <strong className="mono">tauri-cordis Host</strong>
                <span>{zh ? "版本化服务、依赖注入与热重载" : "Versioned services, DI & live HMR"}</span>
              </div>
            </div>
            <span className="arch-arrow mono">⇄ SLOTS</span>
            <div className="arch-node">
              <Blocks size={18} />
              <div>
                <strong className="mono">React Island UI</strong>
                <span>{zh ? "收起条胶囊、展开页签与独立窗口" : "Collapsed pills, tabs & detached windows"}</span>
              </div>
            </div>
          </div>

          <div className="scaffold-bar">
            <div className="scaffold-cmd mono">
              <span className="sb-cmd-prompt">$</span>
              <code>npm create fuyu-plugin@latest</code>
            </div>
            <div className="scaffold-actions">
              <button type="button" className="btn btn-cyber scaffold-copy" onClick={copyScaffold}>
                {copiedCmd ? <Check size={14} /> : <Copy size={14} />}
                <span>{copiedCmd ? (zh ? "已复制" : "Copied") : (zh ? "复制命令" : "Copy CLI")}</span>
              </button>
              <a
                href={RELEASE_URLS.cordis}
                target="_blank"
                rel="noreferrer"
                className="btn btn-ghost scaffold-copy"
                onClick={() => sfx.click()}
              >
                <span>tauri-cordis</span>
                <ArrowUpRight size={14} />
              </a>
            </div>
          </div>
        </div>

        <div className="plugin-live-preview">
          <div className="plp-label mono">
            <Sparkles size={13} /> {zh ? "点击下方任意插件预览上岛效果" : "CLICK ANY PLUGIN TO PREVIEW ITS ISLAND SLOT"}
          </div>
          <div className="plp-capsule">
            <span className="plp-slot mono">{selectedPlugin.slot}</span>
            <strong>{zh ? selectedPlugin.nameZh : selectedPlugin.nameEn}</strong>
            <span className="plp-sep">·</span>
            <span className="plp-output mono">{zh ? selectedPlugin.previewZh : selectedPlugin.previewEn}</span>
          </div>
        </div>

        <div className="plugin-filter-bar">
          <div className="plugin-count mono">
            <ShieldCheck size={14} />
            <span>
              {zh
                ? `${OFFICIAL_PLUGINS.length} 个官方 v3 插件 · 源码审核上架`
                : `${OFFICIAL_PLUGINS.length} Official v3 Plugins · Source-Audited`}
            </span>
          </div>
          <div className="filter-pills mono">
            {(["all", "productivity", "system", "dev", "media"] as const).map((c) => (
              <button
                key={c}
                type="button"
                className={cat === c ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  setCat(c);
                }}
              >
                {c.toUpperCase()}
              </button>
            ))}
          </div>
        </div>

        <div className="plugin-grid">
          {visible.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`plugin-card glass-panel ${selectedId === p.id ? "selected" : ""}`}
              onClick={() => {
                sfx.click();
                setSelectedId(p.id);
              }}
            >
              <div className="plugin-card-top">
                <strong>{zh ? p.nameZh : p.nameEn}</strong>
                <span className="plugin-slot mono">{p.slot}</span>
              </div>
              <p>{zh ? p.descZh : p.descEn}</p>
              <div className="plugin-id mono">@fuyu/{p.id}</div>
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}
