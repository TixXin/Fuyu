import { useState } from "react";
import { Copy, Check, ArrowUpRight } from "lucide-react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import { OFFICIAL_PLUGINS, RELEASE_URLS, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface PluginEcosystemSectionProps {
  lang: Lang;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
}

export function PluginEcosystemSection({ lang, liveMood, jellyStyle }: PluginEcosystemSectionProps) {
  const zh = lang === "zh";
  const [cat, setCat] = useState<"all" | "productivity" | "system" | "dev" | "media">("all");
  const [selectedId, setSelectedId] = useState(OFFICIAL_PLUGINS[0].id);
  const [copiedCmd, setCopiedCmd] = useState(false);

  const visible = cat === "all" ? OFFICIAL_PLUGINS : OFFICIAL_PLUGINS.filter((p) => p.category === cat);
  const selected = OFFICIAL_PLUGINS.find((p) => p.id === selectedId) ?? OFFICIAL_PLUGINS[0];

  const copyScaffold = () => {
    sfx.approve();
    setCopiedCmd(true);
    if (navigator.clipboard) {
      void navigator.clipboard.writeText("npm create fuyu-plugin@latest").catch(() => {});
    }
    window.setTimeout(() => setCopiedCmd(false), 1800);
  };

  return (
    <section id="plugins" className="chapter">
      <div className="container">
        <div className="plugin-header-row">
          <div>
            <span className="chapter-eyebrow">{zh ? "插件平台 v3 · tauri-cordis" : "Plugin Platform v3 · tauri-cordis"}</span>
            <h2 className="chapter-title">
              {zh ? (
                <>
                  万物皆插件，
                  <span className="chapter-title-muted">岛上缺什么自己加。</span>
                </>
              ) : (
                <>
                  Everything is a plugin.
                  <span className="chapter-title-muted"> Extend every slot.</span>
                </>
              )}
            </h2>
            <p className="chapter-lead">
              {zh
                ? "后台逻辑跑在隔离的 Node 宿主进程，界面用 React 挂载进岛屿插槽；官方市场坚持源码构建与逐版审核。底层框架 tauri-cordis 以 MIT 独立开源。"
                : "Isolated Node host services meet React island slots, audited from source on every release. Powered by our MIT-licensed tauri-cordis runtime."}
            </p>
          </div>

          <div className="plugin-cli-box">
            <div className="plugin-cli-cmd mono">
              <span>$</span>
              <code>npm create fuyu-plugin@latest</code>
            </div>
            <div className="plugin-cli-actions">
              <button type="button" className="btn btn-outline btn-sm" onClick={copyScaffold}>
                {copiedCmd ? <Check size={13} /> : <Copy size={13} />}
                <span>{copiedCmd ? (zh ? "已复制" : "Copied") : (zh ? "复制命令" : "Copy")}</span>
              </button>
              <a
                href={RELEASE_URLS.cordis}
                target="_blank"
                rel="noreferrer"
                className="btn btn-subtle btn-sm"
                onClick={() => sfx.click()}
              >
                <span>tauri-cordis</span>
                <ArrowUpRight size={13} />
              </a>
            </div>
          </div>
        </div>

        <div className="plugin-stage-island">
          <div className="psi-arch-line mono">
            <span>Rust / Tauri 2 Kernel</span>
            <i>—</i>
            <span>tauri-cordis Node Host</span>
            <i>—</i>
            <span>React Island Slots</span>
          </div>

          <div className="psi-live-notch">
            <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={24} trackCursor={false} />
            <span className="psi-live-name">{zh ? selected.nameZh : selected.nameEn}</span>
            <span className="psi-live-sep">·</span>
            <span className="psi-live-val mono">{zh ? selected.previewZh : selected.previewEn}</span>
            <span className="psi-live-slot mono">{selected.slot}</span>
          </div>
        </div>

        <div className="plugin-index-toolbar">
          <span className="plugin-index-note">
            {zh ? "点击或悬停任意官方插件，在上方小岛实时预览上岛形态" : "Hover or click any official plugin to preview it in the island above"}
          </span>
          <div className="plugin-cat-tabs">
            {(
              [
                ["all", "全部", "All"],
                ["productivity", "效率", "Productivity"],
                ["system", "系统", "System"],
                ["dev", "开发", "Dev"],
                ["media", "媒体", "Media"],
              ] as const
            ).map(([key, labelZh, labelEn]) => (
              <button
                key={key}
                type="button"
                className={cat === key ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  setCat(key);
                }}
              >
                {zh ? labelZh : labelEn}
              </button>
            ))}
          </div>
        </div>

        <div className="plugin-index-list">
          {visible.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`plugin-index-row ${selectedId === p.id ? "active" : ""}`}
              onMouseEnter={() => setSelectedId(p.id)}
              onClick={() => {
                sfx.click();
                setSelectedId(p.id);
              }}
            >
              <strong>{zh ? p.nameZh : p.nameEn}</strong>
              <span className="pir-desc">{zh ? p.descZh : p.descEn}</span>
              <span className="pir-slot mono">{p.slot}</span>
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}
