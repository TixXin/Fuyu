import { useEffect, useState, useSyncExternalStore, type Dispatch, type SetStateAction } from "react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { withEverythingReset } from "../../lib/settings/settings";
import type { IslandSettings } from "../../lib/settings/types";
import { AboutHero } from "../../features/updater/AboutHero";
import { UpdateDiagnosticsRow } from "../../features/updater/UpdateDiagnosticsRow";
import { WhatsNew } from "../../features/updater/WhatsNew";
import { getUpdateState, subscribeToUpdate } from "../../features/updater/updaterController";
import { useTranslation } from "../../i18n";
import { openOnboardingWindow, openWhatsNewOnboardingWindow } from "../onboarding/api";
import { AboutPluginSystem } from "./AboutPluginSystem";
import { FeatureTipsRow } from "./FeatureTipsRow";
import { AppUsageRow } from "./AppUsageRow";
import type { SettingsCategory } from "./categories";
import { QuitIslandRow } from "./QuitIslandRow";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { settingsSections } from "./slots/sectionSlot";

const CONFIRM_TIMEOUT_MS = 4_000;

type AboutSectionProps = { onSettingsChange: Dispatch<SetStateAction<IslandSettings>> };

type AboutTabPage = "about" | "aboutChangelog" | "aboutPlugins" | "aboutHelp" | "aboutContributors";

function HelpSection({ onOpenPage }: { onOpenPage: (page: SettingsCategory) => void }) {
  const text = useTranslation().settings.project;
  return (
    <SettingsGroup title={text.helpTitle}>
      <SettingsRow
        title={text.guide}
        hint={text.guideHint}
        control={
          <>
            <SettingsLinkButton onClick={openOnboardingWindow}>{text.guideAction}</SettingsLinkButton>
            <SettingsLinkButton onClick={() => openWhatsNewOnboardingWindow()}>{text.whatsNewGuideAction}</SettingsLinkButton>
          </>
        }
      />
      <FeatureTipsRow />
      <UpdateDiagnosticsRow />
      <AppUsageRow onOpenDiagnostics={() => onOpenPage("pluginDiagnostics")} />
    </SettingsGroup>
  );
}

function SystemSection({ onSettingsChange }: AboutSectionProps) {
  const text = useTranslation().settings.project;
  const [confirming, setConfirming] = useState(false);

  useEffect(() => {
    if (!confirming) return;
    const timeout = window.setTimeout(() => setConfirming(false), CONFIRM_TIMEOUT_MS);
    return () => window.clearTimeout(timeout);
  }, [confirming]);

  return (
    <div className="about-danger">
      <SettingsGroup title={text.systemTitle}>
        <SettingsRow
          title={text.resetAll}
          description={text.resetAllHint}
          control={
            confirming ? (
              <>
                <SettingsLinkButton onClick={() => setConfirming(false)}>{text.resetAllCancel}</SettingsLinkButton>
                <SettingsLinkButton
                  tone="danger"
                  onClick={() => {
                    setConfirming(false);
                    onSettingsChange(withEverythingReset);
                  }}
                >
                  {text.resetAllConfirm}
                </SettingsLinkButton>
              </>
            ) : (
              <SettingsLinkButton tone="danger" onClick={() => setConfirming(true)}>{text.resetAllAction}</SettingsLinkButton>
            )
          }
        />
        <QuitIslandRow />
      </SettingsGroup>
    </div>
  );
}

function Colophon() {
  const text = useTranslation().settings.project;
  const version = useSyncExternalStore(subscribeToUpdate, () => getUpdateState().version);
  return <p className="about-colophon">{text.colophon(version)}</p>;
}

const sections = settingsSections<AboutSectionProps, AboutTabPage>();

export function AboutSettingsPage({ tab, onOpenPage, ...props }: AboutSectionProps & { tab: AboutTabPage; onOpenPage: (page: SettingsCategory) => void }) {
  return (
    <div className="about-page">
      {tab === "about" && (
        <>
          <AboutHero />
          <WhatsNew />
        </>
      )}
      <SlotView slot={sections} group={tab} props={props} />
      {tab === "about" && <SystemSection onSettingsChange={props.onSettingsChange} />}
      {tab === "aboutPlugins" && <AboutPluginSystem onOpenPage={onOpenPage} />}
      {tab === "aboutHelp" && <HelpSection onOpenPage={onOpenPage} />}
      <Colophon />
    </div>
  );
}
