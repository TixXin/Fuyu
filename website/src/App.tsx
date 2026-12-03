import { useEffect, useState } from "react";
import { TopOrbitalNav } from "./components/TopOrbitalNav";
import { HeroStage } from "./components/HeroStage";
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
  const [liveMood, setLiveMood] = useState<JellyMood>("waiting");
  const [jellyStyle, setJellyStyle] = useState<JellyStyle>("vector");
  const [cinemaOpen, setCinemaOpen] = useState(false);
  const [cinemaIndex, setCinemaIndex] = useState(0);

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

  const openCinema = (idx = 0) => {
    setCinemaIndex(idx);
    setCinemaOpen(true);
  };

  return (
    <div className="site-shell">
      <TopOrbitalNav
        lang={lang}
        onToggleLang={() => setLang((l) => (l === "zh" ? "en" : "zh"))}
        sfxOn={sfxOn}
        onToggleSfx={handleToggleSfx}
      />

      <main>
        <HeroStage
          lang={lang}
          liveMood={liveMood}
          onChangeMood={setLiveMood}
          jellyStyle={jellyStyle}
          onChangeJellyStyle={setJellyStyle}
          onOpenCinema={() => openCinema(0)}
        />

        <div className="hairline-rule" />

        <AgentMatrixSection
          lang={lang}
          jellyStyle={jellyStyle}
          onChangeJellyStyle={setJellyStyle}
          onSyncMood={setLiveMood}
        />

        <div className="hairline-rule" />

        <CapabilitiesBento lang={lang} />

        <div className="hairline-rule" />

        <PluginEcosystemSection
          lang={lang}
          liveMood={liveMood}
          jellyStyle={jellyStyle}
        />

        <div className="hairline-rule" />

        <DownloadFooterSection
          lang={lang}
          onOpenCinema={openCinema}
        />
      </main>

      <PromoCinemaModal
        open={cinemaOpen}
        initialIndex={cinemaIndex}
        lang={lang}
        onClose={() => setCinemaOpen(false)}
      />
    </div>
  );
}
