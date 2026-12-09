import { useState } from "react";
import { ArrowUpRight, Check, Copy, Wifi, WifiOff } from "lucide-react";
import { JellyfishAvatar } from "./JellyfishAvatar";
import { PluginWallBackdrop } from "./PluginWallBackdrop";
import { RELEASE_URLS, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { MARKET_PLUGINS, type MarketPlugin } from "../data/pluginsData";
import { getSiteUrl } from "../utils/sitePrefs";
import { sfx } from "../utils/sfx";
import "./PluginEcosystemSection.css";

interface PluginEcosystemSectionProps {
  lang: Lang;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
}

type FilterTab = "all" | "official" | "community" | "efficiency" | "tools" | "dev" | "other";

const FEATURED_IDS = ["weather", "system-monitor", "pomodoro", "world-clock", "external-storage", "mcp-keeper"];

export function PluginEcosystemSection({ lang, liveMood, jellyStyle }: PluginEcosystemSectionProps) {
  const zh = lang === "zh";
  const [filter, setFilter] = useState<FilterTab>("all");
  const [offlineOnly, setOfflineOnly] = useState(false);
  const [selectedId, setSelectedId] = useState(MARKET_PLUGINS[0].id);
  const [copiedCmd, setCopiedCmd] = useState(false);

  const visible = MARKET_PLUGINS.filter((p) => {
    if (offlineOnly && p.network) return false;
    if (filter === "all") return true;
    if (filter === "official") return p.official;
    if (filter === "community") return !p.official;
    if (filter === "other") return p.category === "info" || p.category === "todo" || p.category === "media";
    return p.category === filter;
  });

  const selected: MarketPlugin =
    MARKET_PLUGINS.find((p) => p.id === selectedId) ?? visible[0] ?? MARKET_PLUGINS[0];

  const officialCount = MARKET_PLUGINS.filter((p) => p.official).length;
  const communityCount = MARKET_PLUGINS.length - officialCount;
  const offlineCount = MARKET_PLUGINS.filter((p) => !p.network).length;
  const featuredPlugins = FEATURED_IDS.map((id) => MARKET_PLUGINS.find((p) => p.id === id)).filter(
    (p): p is MarketPlugin => Boolean(p),
  );

  const copyScaffold = () => {
    sfx.approve();
    setCopiedCmd(true);
    if (navigator.clipboard) {
      void navigator.clipboard.writeText("npm create fuyu-plugin@latest").catch(() => {});
    }
    window.setTimeout(() => setCopiedCmd(false), 1800);
  };

  const tabs: Array<{ key: FilterTab; zh: string; en: string }> = [
    { key: "all", zh: `全部 ${MARKET_PLUGINS.length}`, en: `All ${MARKET_PLUGINS.length}` },
    { key: "official", zh: `官方 ${officialCount}`, en: `Official ${officialCount}` },
    { key: "community", zh: `社区 ${communityCount}`, en: `Community ${communityCount}` },
    { key: "efficiency", zh: "效率", en: "Productivity" },
    { key: "tools", zh: "工具", en: "Tools" },
    { key: "dev", zh: "开发", en: "Dev" },
    { key: "other", zh: "资讯与媒体", en: "Info & Media" },
  ];

  return (
    <section id="plugins" className="plugin-section-wrap">
      <div className="plugin-wall-hero">
        <PluginWallBackdrop lang={lang} />

        <div className="container plugin-wall-fg">
          <div className="plugin-wall-eyebrow">
            <span className="pw-eyebrow-tag">{zh ? "插件平台 v3" : "Plugin Platform v3"}</span>
            <span>
              {zh
                ? `现成的 ${MARKET_PLUGINS.length} 款已在岛上，剩下的等你来写`
                : `${MARKET_PLUGINS.length} plugins ready on-island, build the rest`}
            </span>
          </div>

          <h2 className="plugin-wall-title">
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

          <p className="plugin-wall-sub">
            {zh
              ? "从插件市场装天气、系统监控、番茄钟与社区工具，或用 TypeScript + React 写一个自己的：底层框架 tauri-cordis 以 MIT 独立开源。"
              : "Install weather, monitor, pomodoro and community plugins — or write your own in TypeScript + React on MIT-licensed tauri-cordis."}
          </p>

          <div className="plugin-wall-cmd mono">
            <span>$</span>
            <code>npm create fuyu-plugin@latest</code>
            <button type="button" onClick={copyScaffold}>
              {copiedCmd ? <Check size={13} /> : <Copy size={13} />}
              <span>{copiedCmd ? (zh ? "已复制" : "Copied") : (zh ? "复制" : "Copy")}</span>
            </button>
          </div>

          <div className="plugin-wall-trust">
            <span><Check size={13} /> {zh ? "一条命令起步" : "One-command scaffold"}</span>
            <span><Check size={13} /> {zh ? "市场从源码构建" : "Built from source"}</span>
            <span><Check size={13} /> {zh ? "每个版本都审" : "Reviewed every release"}</span>
          </div>

          <div className="plugin-wall-quick-pills">
            {featuredPlugins.map((p) => (
              <button
                key={p.id}
                type="button"
                className={selected.id === p.id ? "active" : ""}
                onClick={() => {
                  sfx.click();
                  setSelectedId(p.id);
                }}
              >
                {zh ? p.nameZh : p.nameEn}
              </button>
            ))}
          </div>

          <div className="plugin-wall-ctas">
            <a
              href={getSiteUrl(lang, "/plugins/")}
              target="_blank"
              rel="noreferrer"
              className="btn btn-solid btn-sm"
              onClick={() => sfx.click()}
            >
              <span>{zh ? "逛插件市场" : "Browse Market"}</span>
              <ArrowUpRight size={14} />
            </a>
            <a
              href={getSiteUrl(lang, "/docs/")}
              target="_blank"
              rel="noreferrer"
              className="btn btn-outline btn-sm"
              onClick={() => sfx.click()}
            >
              <span>{zh ? "插件开发文档" : "Plugin Docs"}</span>
              <ArrowUpRight size={14} />
            </a>
            <a
              href={RELEASE_URLS.cordis}
              target="_blank"
              rel="noreferrer"
              className="btn btn-subtle btn-sm"
              onClick={() => sfx.click()}
            >
              <span>tauri-cordis</span>
              <ArrowUpRight size={14} />
            </a>
          </div>
        </div>
      </div>

      <div className="plugin-catalog-band">
        <div className="container">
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
              <span className={`psi-net-pill ${selected.network ? "is-net" : "is-offline"}`}>
                {selected.network ? <Wifi size={11} /> : <WifiOff size={11} />}
                {selected.network ? (zh ? "联网" : "Network") : (zh ? "不联网" : "Offline")}
              </span>
            </div>

            <div className="psi-selected-meta">
              <span>{zh ? selected.descZh : selected.descEn}</span>
              <a
                href={getSiteUrl(lang, `/plugins/${selected.slug}`)}
                target="_blank"
                rel="noreferrer"
                className="psi-detail-link mono"
              >
                <span>
                  {selected.author} · v{selected.version}
                </span>
                <ArrowUpRight size={12} />
              </a>
            </div>
          </div>

          <div className="plugin-index-toolbar">
            <div className="plugin-cat-tabs">
              {tabs.map((t) => (
                <button
                  key={t.key}
                  type="button"
                  className={filter === t.key ? "active" : ""}
                  onClick={() => {
                    sfx.click();
                    setFilter(t.key);
                  }}
                >
                  {zh ? t.zh : t.en}
                </button>
              ))}
            </div>

            <button
              type="button"
              className={`plugin-offline-toggle ${offlineOnly ? "active" : ""}`}
              onClick={() => {
                sfx.click();
                setOfflineOnly((v) => !v);
              }}
            >
              <WifiOff size={12} />
              <span>{zh ? `仅看不联网 (${offlineCount})` : `Offline Only (${offlineCount})`}</span>
            </button>
          </div>

          <div className="plugin-index-list">
            {visible.map((p) => (
              <button
                key={p.id}
                type="button"
                className={`plugin-index-row plugin-row-v2 ${selected.id === p.id ? "active" : ""}`}
                onMouseEnter={() => setSelectedId(p.id)}
                onClick={() => {
                  sfx.click();
                  setSelectedId(p.id);
                }}
              >
                <div className="pir-top-line">
                  <div className="pir-name-col">
                    <strong>{zh ? p.nameZh : p.nameEn}</strong>
                    <span className={`pir-origin ${p.official ? "is-official" : "is-community"}`}>
                      {p.official ? (zh ? "官方" : "Official") : p.author}
                    </span>
                  </div>
                  <div className="pir-meta-col">
                    <span className={`pir-net ${p.network ? "is-net" : "is-offline"}`}>
                      {p.network ? (zh ? "联网" : "Net") : (zh ? "不联网" : "Offline")}
                    </span>
                    <span className="pir-slot mono">v{p.version}</span>
                  </div>
                </div>
                <span className="pir-desc">{zh ? p.descZh : p.descEn}</span>
              </button>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
