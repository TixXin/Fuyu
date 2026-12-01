import { useCallback, useEffect, useState } from "react";
import { StarfieldCanvas } from "./components/StarfieldCanvas";
import { TopOrbitalNav } from "./components/TopOrbitalNav";
import { HeroStage } from "./components/HeroStage";
import { IslandSandbox } from "./components/sandbox/IslandSandbox";
import { AgentMatrixSection } from "./components/AgentMatrixSection";
import { CapabilitiesBento } from "./components/CapabilitiesBento";
import { PluginEcosystemSection } from "./components/PluginEcosystemSection";
import { DownloadFooterSection } from "./components/DownloadFooterSection";
import { PromoCinemaModal } from "./components/PromoCinemaModal";
import type { JellyMood, JellyStyle, Lang } from "./data/siteData";
import { setSfxEnabled } from "./utils/sfx";
import "./components/Sections.css";

export function App() {
  const [lang, setLang] = useState<Lang>("zh");
  const [sfxOn, setSfxOn] = useState(true);
  const [ecoMotion, setEcoMotion] = useState(false);
  const [liveMood, setLiveMood] = useState<JellyMood>("waiting");
  const [jellyStyle, setJellyStyle] = useState<JellyStyle>("vector");
  const [liveStatusText, setLiveStatusText] = useState("♪ 我把今天放在一座岛上");
  const [musicPlaying, setMusicPlaying] = useState(true);
  const [cinemaOpen, setCinemaOpen] = useState(false);

  useEffect(() => {
    const hash = window.location.hash.replace("#", "");
    if (!hash) return;
    const target = document.getElementById(hash);
    if (target) target.scrollIntoView({ behavior: "auto", block: "start" });
  }, []);

  const handleToggleSfx = () => {
    setSfxOn((prev) => {
      const next = !prev;
      setSfxEnabled(next);
      return next;
    });
  };

  const handleJumpSandbox = () => {
    const el = document.getElementById("sandbox");
    if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
  };

  const handlePokeJelly = () => {
    const order: JellyMood[] = ["completed", "running", "waiting", "compacting", "idle"];
    const next = order[(order.indexOf(liveMood) + 1) % order.length];
    setLiveMood(next);
  };

  const handleStatusBroadcast = useCallback((text: string, playing: boolean) => {
    setLiveStatusText(text);
    setMusicPlaying(playing);
  }, []);

  return (
    <div className={`site-shell ${ecoMotion ? "eco-motion" : ""}`}>
      <StarfieldCanvas ecoMotion={ecoMotion} />
      <div className="grid-backdrop" aria-hidden="true" />
      <div className="scanline-veil" aria-hidden="true" />

      <TopOrbitalNav
        lang={lang}
        onToggleLang={() => setLang((l) => (l === "zh" ? "en" : "zh"))}
        sfxOn={sfxOn}
        onToggleSfx={handleToggleSfx}
        ecoMotion={ecoMotion}
        onToggleEco={() => setEcoMotion((v) => !v)}
        liveMood={liveMood}
        jellyStyle={jellyStyle}
        liveStatusText={liveStatusText}
        musicPlaying={musicPlaying}
        onJumpSandbox={handleJumpSandbox}
        onOpenCinema={() => setCinemaOpen(true)}
      />

      <main>
        <HeroStage
          lang={lang}
          liveMood={liveMood}
          jellyStyle={jellyStyle}
          onPokeJelly={handlePokeJelly}
          onJumpSandbox={handleJumpSandbox}
          onOpenCinema={() => setCinemaOpen(true)}
        />

        <div className="divider-beam" />

        <IslandSandbox
          lang={lang}
          liveMood={liveMood}
          onChangeMood={setLiveMood}
          jellyStyle={jellyStyle}
          onChangeJellyStyle={setJellyStyle}
          onStatusBroadcast={handleStatusBroadcast}
        />

        <div className="divider-beam" />

        <AgentMatrixSection
          lang={lang}
          jellyStyle={jellyStyle}
          onChangeJellyStyle={setJellyStyle}
          onSyncMood={setLiveMood}
        />

        <div className="divider-beam" />

        <CapabilitiesBento
          lang={lang}
          liveMood={liveMood}
          jellyStyle={jellyStyle}
          onChangeJellyStyle={setJellyStyle}
        />

        <div className="divider-beam" />

        <PluginEcosystemSection lang={lang} />

        <div className="divider-beam" />

        <DownloadFooterSection
          lang={lang}
          liveMood={liveMood}
          jellyStyle={jellyStyle}
          onOpenCinema={() => setCinemaOpen(true)}
        />
      </main>

      <PromoCinemaModal
        open={cinemaOpen}
        lang={lang}
        onClose={() => setCinemaOpen(false)}
      />
    </div>
  );
}
