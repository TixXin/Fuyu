import { useEffect, useState } from "react";
import { TopOrbitalNav } from "./components/TopOrbitalNav";
import { HeroStage } from "./components/HeroStage";
import { AgentMatrixSection } from "./components/AgentMatrixSection";
import { AgentAlertsSection } from "./components/AgentAlertsSection";
import { CapabilitiesBento } from "./components/CapabilitiesBento";
import { PluginEcosystemSection } from "./components/PluginEcosystemSection";
import { PluginWallBackdrop } from "./components/PluginWallBackdrop";
import { AiPluginSkillSection } from "./components/AiPluginSkillSection";
import { DownloadFooterSection } from "./components/DownloadFooterSection";
import { PromoCinemaModal } from "./components/PromoCinemaModal";
import { MacInstallModal } from "./components/MacInstallModal";
import { PrivacyPage } from "./components/PrivacyPage";
import type { JellyMood, JellyStyle, Lang } from "./data/siteData";
import { useLiveSiteStats } from "./utils/liveStats";
import {
  detectInitialLang,
  detectVisitorOs,
  isPrivacyPath,
  persistLang,
  syncDocumentMeta,
} from "./utils/sitePrefs";
import { setSfxEnabled } from "./utils/sfx";
import "./components/Sections.css";
import "./components/SectionsPlugins.css";
import "./components/SectionsDownload.css";

export function App() {
  const [privacyView] = useState(isPrivacyPath);
  const [lang, setLang] = useState<Lang>(detectInitialLang);
  const [visitorOs] = useState(detectVisitorOs);
  const stats = useLiveSiteStats();
  const [sfxOn, setSfxOn] = useState(true);
  const [liveMood, setLiveMood] = useState<JellyMood>("waiting");
  const [jellyStyle, setJellyStyle] = useState<JellyStyle>("vector");
  const [cinemaOpen, setCinemaOpen] = useState(false);
  const [cinemaIndex, setCinemaIndex] = useState(0);
  const [macGuideOpen, setMacGuideOpen] = useState(false);

  useEffect(() => {
    if (!privacyView) syncDocumentMeta(lang);
  }, [lang, privacyView]);

  useEffect(() => {
    const syncHash = () => {
      const hash = window.location.hash.replace("#", "");
      if (!hash) return;
      if (hash === "mac-install") {
        setMacGuideOpen(true);
        return;
      }
      const target = document.getElementById(hash);
      if (target) target.scrollIntoView({ behavior: "auto", block: "start" });
    };
    syncHash();
    window.addEventListener("hashchange", syncHash);
    return () => window.removeEventListener("hashchange", syncHash);
  }, []);

  const handleToggleLang = () => {
    setLang((prev) => {
      const next: Lang = prev === "zh" ? "en" : "zh";
      persistLang(next);
      return next;
    });
  };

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

  const handleChangeLang = (next: Lang) => {
    persistLang(next);
    setLang(next);
  };

  if (privacyView) {
    return <PrivacyPage lang={lang} onChangeLang={handleChangeLang} />;
  }

  const primaryDownloadUrl =
    visitorOs === "macos" ? stats.macDirectUrl : stats.winDirectUrl;

  return (
    <div className="site-shell">
      <TopOrbitalNav
        lang={lang}
        onToggleLang={handleToggleLang}
        sfxOn={sfxOn}
        onToggleSfx={handleToggleSfx}
        primaryDownloadUrl={primaryDownloadUrl}
      />

      <main>
        <HeroStage
          lang={lang}
          visitorOs={visitorOs}
          stats={stats}
          liveMood={liveMood}
          onChangeMood={setLiveMood}
          jellyStyle={jellyStyle}
          onChangeJellyStyle={setJellyStyle}
          onOpenCinema={() => openCinema(0)}
          onOpenMacGuide={() => setMacGuideOpen(true)}
        />

        <div className="hairline-rule" />

        <AgentMatrixSection
          lang={lang}
          jellyStyle={jellyStyle}
          onChangeJellyStyle={setJellyStyle}
          onSyncMood={setLiveMood}
        />

        <div className="hairline-rule" />

        <AgentAlertsSection
          lang={lang}
          jellyStyle={jellyStyle}
          onSyncMood={setLiveMood}
        />

        <div className="hairline-rule" />

        <CapabilitiesBento lang={lang} />

        <div className="hairline-rule" />

        <div className="plugin-cosmos-zone">
          <PluginWallBackdrop lang={lang} />
          <div className="plugin-cosmos-content">
            <PluginEcosystemSection
              lang={lang}
              liveMood={liveMood}
              jellyStyle={jellyStyle}
            />

            <div className="hairline-rule" />

            <AiPluginSkillSection
              lang={lang}
              liveMood={liveMood}
              jellyStyle={jellyStyle}
            />
          </div>
        </div>

        <div className="hairline-rule" />

        <DownloadFooterSection
          lang={lang}
          visitorOs={visitorOs}
          stats={stats}
          onOpenCinema={openCinema}
          onOpenMacGuide={() => setMacGuideOpen(true)}
        />
      </main>

      <PromoCinemaModal
        open={cinemaOpen}
        initialIndex={cinemaIndex}
        lang={lang}
        onClose={() => setCinemaOpen(false)}
      />

      <MacInstallModal
        open={macGuideOpen}
        lang={lang}
        version={stats.version}
        macDirectUrl={stats.macDirectUrl}
        macIntelUrl={stats.macIntelUrl}
        onClose={() => setMacGuideOpen(false)}
      />
    </div>
  );
}
