import { useState } from "react";
import { ArrowUpRight, Download, Heart, HeartHandshake, User, Wifi, WifiOff } from "lucide-react";
import type { Lang } from "../data/siteData";
import { formatCount, type MarketPlugin } from "../data/pluginsData";
import type { PluginLikes } from "../utils/pluginLikes";
import { sfx } from "../utils/sfx";
import "./PluginDetailCard.css";

interface PluginDetailCardProps {
  plugin: MarketPlugin;
  lang: Lang;
  likes: PluginLikes;
  onPickAuthor: (author: string) => void;
}

const TIER_LABEL: Record<MarketPlugin["tier"], { zh: string; en: string }> = {
  official: { zh: "官方", en: "Official" },
  recommended: { zh: "推荐", en: "Recommended" },
  verified: { zh: "已核查", en: "Verified" },
  community: { zh: "社区", en: "Community" },
};

const PLATFORM_LABEL: Record<string, string> = { windows: "Windows", macos: "macOS", linux: "Linux" };

export function PluginIcon({ plugin, size }: { plugin: MarketPlugin; size: number }) {
  const [failed, setFailed] = useState(false);
  const letter = (plugin.nameEn || plugin.id).slice(0, 1).toUpperCase();
  if (!plugin.icon || failed) {
    return (
      <span className="pdc-icon pdc-icon-fallback" style={{ width: size, height: size }} aria-hidden="true">
        {letter}
      </span>
    );
  }
  return (
    <img
      className="pdc-icon"
      src={`${import.meta.env.BASE_URL}${plugin.icon}`}
      width={size}
      height={size}
      alt=""
      loading="lazy"
      referrerPolicy="no-referrer"
      onError={() => setFailed(true)}
    />
  );
}

export function PluginDetailCard({ plugin, lang, likes, onPickAuthor }: PluginDetailCardProps) {
  const zh = lang === "zh";
  const liked = likes.liked.has(plugin.name);
  const likeCount = likes.counts[plugin.name];
  const platforms = plugin.platforms.map((p) => PLATFORM_LABEL[p] ?? p).join(" · ");

  return (
    <article className="pdc-card" aria-live="polite">
      <header className="pdc-head">
        <PluginIcon plugin={plugin} size={44} />
        <div className="pdc-title">
          <strong>{zh ? plugin.nameZh : plugin.nameEn}</strong>
          <span className="pdc-name mono">{plugin.name}</span>
        </div>
        <span className={`pdc-tier is-${plugin.tier}`}>{zh ? TIER_LABEL[plugin.tier].zh : TIER_LABEL[plugin.tier].en}</span>
      </header>

      <p className="pdc-desc">{zh ? plugin.descZh : plugin.descEn}</p>

      <dl className="pdc-facts">
        <div>
          <dt>{zh ? "下载量" : "Downloads"}</dt>
          <dd className="mono">
            <Download size={12} /> {formatCount(plugin.installs, lang)}
          </dd>
        </div>
        <div>
          <dt>{zh ? "版本" : "Version"}</dt>
          <dd className="mono">v{plugin.version}</dd>
        </div>
        <div>
          <dt>{zh ? "平台" : "Platforms"}</dt>
          <dd>{platforms || "-"}</dd>
        </div>
        <div>
          <dt>{zh ? "网络" : "Network"}</dt>
          <dd className={plugin.network ? "is-net" : "is-offline"}>
            {plugin.network ? <Wifi size={12} /> : <WifiOff size={12} />}
            {plugin.network ? (zh ? "联网" : "Uses network") : (zh ? "不联网" : "Offline")}
          </dd>
        </div>
      </dl>

      <div className="pdc-author">
        <User size={13} />
        <span>{zh ? "作者" : "Author"}</span>
        <button type="button" className="pdc-author-pick mono" onClick={() => { sfx.click(); onPickAuthor(plugin.author); }}>
          {plugin.author}
        </button>
        <a className="pdc-author-link" href={plugin.authorUrl} target="_blank" rel="noreferrer" onClick={() => sfx.click()}>
          <span>{zh ? "作者主页" : "Profile"}</span>
          <ArrowUpRight size={12} />
        </a>
      </div>

      <div className="pdc-actions">
        <a className="btn btn-solid btn-sm" href={plugin.installLink} onClick={() => sfx.approve()}>
          <Download size={14} />
          <span>{zh ? "在浮屿中安装" : "Install in Fuyu"}</span>
        </a>
        {plugin.funding ? (
          <a className="btn btn-outline btn-sm" href={plugin.funding} target="_blank" rel="noreferrer" onClick={() => sfx.click()}>
            <HeartHandshake size={14} />
            <span>{zh ? "赞助作者" : "Sponsor"}</span>
          </a>
        ) : null}
        {likes.enabled ? (
          <button
            type="button"
            className={`btn btn-subtle btn-sm pdc-like ${liked ? "is-liked" : ""}`}
            aria-pressed={liked}
            onClick={() => {
              sfx.click();
              likes.toggle(plugin.name);
            }}
          >
            <Heart size={14} />
            <span>{typeof likeCount === "number" ? formatCount(likeCount, lang) : zh ? "点赞" : "Like"}</span>
          </button>
        ) : null}
        {plugin.repository ? (
          <a className="btn btn-subtle btn-sm" href={plugin.repository} target="_blank" rel="noreferrer" onClick={() => sfx.click()}>
            <span>{zh ? "源码" : "Source"}</span>
            <ArrowUpRight size={14} />
          </a>
        ) : null}
      </div>
    </article>
  );
}
