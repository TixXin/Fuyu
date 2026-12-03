import { ArrowUpRight, Download, Play } from "lucide-react";
import { IslandSandbox } from "./sandbox/IslandSandbox";
import { RELEASE_URLS, type JellyMood, type JellyStyle, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";
import "./HeroStage.css";

interface HeroStageProps {
  lang: Lang;
  liveMood: JellyMood;
  onChangeMood: (m: JellyMood) => void;
  jellyStyle: JellyStyle;
  onChangeJellyStyle: (s: JellyStyle) => void;
  onOpenCinema: () => void;
}

export function HeroStage({
  lang,
  liveMood,
  onChangeMood,
  jellyStyle,
  onChangeJellyStyle,
  onOpenCinema,
}: HeroStageProps) {
  const zh = lang === "zh";

  return (
    <section id="top" className="keynote-hero">
      <div className="hero-studio-light" aria-hidden="true" />

      <div className="container">
        <div className="hero-copy">
          <p className="hero-kicker">
            {zh ? "浮屿 Fuyu · Windows 10/11 & macOS 15+ · AGPL-3.0 开源" : "Fuyu · Windows 10/11 & macOS 15+ · Open Source"}
          </p>

          <h1 className="hero-headline">
            {zh ? (
              <>
                一座岛，
                <span className="hero-headline-dim">收下桌面的零碎。</span>
              </>
            ) : (
              <>
                One island.
                <span className="hero-headline-dim"> Every desktop signal.</span>
              </>
            )}
          </h1>

          <p className="hero-sub">
            {zh
              ? "待办、音乐歌词、消息、剪贴板、翻译与 17 家 AI Agent 状态监控。平时隐在屏幕顶端，需要时丝滑展开，用完自己收回去。"
              : "Todos, synced lyrics, unified messages, clipboard, translation, and 17 AI Agents — resting quietly at the top of your screen."}
          </p>

          <div className="hero-actions">
            <a
              href={RELEASE_URLS.windows}
              target="_blank"
              rel="noreferrer"
              className="btn btn-solid"
              onClick={() => sfx.approve()}
            >
              <Download size={15} />
              <span>{zh ? "免费下载" : "Download Free"}</span>
            </a>

            <button
              type="button"
              className="btn btn-outline"
              onClick={() => {
                sfx.expand();
                onOpenCinema();
              }}
            >
              <Play size={14} />
              <span>{zh ? "观看 43 秒实机影片" : "Watch 43s Film"}</span>
            </button>

            <a
              href={RELEASE_URLS.github}
              target="_blank"
              rel="noreferrer"
              className="hero-text-link"
              onClick={() => sfx.click()}
            >
              <span>GitHub</span>
              <ArrowUpRight size={14} />
            </a>
          </div>
        </div>

        <div className="hero-stage-mount">
          <IslandSandbox
            lang={lang}
            liveMood={liveMood}
            onChangeMood={onChangeMood}
            jellyStyle={jellyStyle}
            onChangeJellyStyle={onChangeJellyStyle}
          />
        </div>
      </div>
    </section>
  );
}
