import { Bot, Check, ChevronRight, Mail, MousePointerClick, Search, Settings } from "lucide-react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import type { RecommendedBundle } from "../../lib/onboarding-bundle/recommend";
import { isMacOS, useDevBuild } from "../../lib/platform";
import type { IslandSettings } from "../../lib/settings/types";
import { useIslandDockEdge } from "../settings/sections/useIslandDockEdge";
import { useIslandTaskbar } from "../settings/sections/useIslandTaskbar";
import type { MarketFocusTarget, SettingsFocusSection } from "../settings/storage";
import { ActHeading } from "./ActHeading";
import type { OnboardingExtensionSpec } from "./flow";
import { activeOnboardingForm } from "./IslandFormsPicker";
import { OriginPicker } from "./OriginPicker";
import type { Persona } from "./personas";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";
import "./ReleaseAct.css";

export function ReleaseAct({
  settings,
  moduleCount,
  extensions,
  bundles,
  personas = [],
  runtime,
  forceOffline = false,
  agentSetupDone,
  launchAtStartup,
  onLaunchAtStartupChange,
  onOpenAgentSetup,
  onStartEmptyIsland,
  onLeaveForSettings,
}: {
  settings: IslandSettings;
  moduleCount: number;
  extensions: readonly OnboardingExtensionSpec[];
  bundles: readonly RecommendedBundle[];
  personas?: readonly Persona[];
  runtime: OnboardingRuntimeController;
  forceOffline?: boolean;
  agentSetupDone: boolean;
  launchAtStartup: boolean;
  onLaunchAtStartupChange: (enabled: boolean) => void;
  onOpenAgentSetup: () => void;
  onStartEmptyIsland: () => void;
  onLeaveForSettings: (section?: SettingsFocusSection, market?: MarketFocusTarget) => void;
}) {
  const t = useTranslation();
  const text = t.onboarding.release;
  const shapeText = t.onboarding.shape;
  const devText = t.settings.devBuild;
  const devBuild = useDevBuild();
  const edge = useIslandDockEdge();
  const taskbar = useIslandTaskbar();
  const activeForm = activeOnboardingForm(edge, taskbar.docked, settings.islandForm);
  const motionLabel =
    settings.islandMotion in shapeText.motions
      ? shapeText.motions[settings.islandMotion as keyof typeof shapeText.motions]
      : settings.islandMotion;

  const ways = [
    [Settings, isMacOS ? text.findByGearMac : text.findByGear],
    [Search, text.findBySearch],
    [MousePointerClick, text.findByMenu],
  ] as const;

  return (
    <>
      <ActHeading title={text.title} lead={text.lead} />
      <div className="release-act__summary">
        <span>
          {text.summaryForm}: <strong>{shapeText.forms[activeForm]}</strong>
        </span>
        <span>
          {text.summaryMotion}: <strong>{motionLabel}</strong>
        </span>
        <span>
          <strong>{text.summaryModules(moduleCount)}</strong>
        </span>
      </div>
      <SettingsGroup>
        <SettingsToggleRow
          title={isMacOS ? text.launchAtStartupMac : text.launchAtStartup}
          description={devBuild ? devText.launchAtStartupOff : isMacOS ? text.launchAtStartupHintMac : text.launchAtStartupHint}
          checked={launchAtStartup}
          disabled={devBuild}
          onChange={onLaunchAtStartupChange}
        />
      </SettingsGroup>
      <OriginPicker
        bundles={bundles}
        personas={personas}
        runtime={runtime}
        forceOffline={forceOffline}
        onStartEmptyIsland={onStartEmptyIsland}
        onLeaveForSettings={onLeaveForSettings}
      />
      {extensions.length > 0 && (
        <section className="release-act__section" aria-label={text.extensionsTitle}>
          <div className="release-act__section-head">
            <h2 className="release-act__section-title">{text.extensionsTitle}</h2>
            <span className="release-act__section-hint">{text.extensionsHint}</span>
          </div>
          <div className="release-act__cards">
            {extensions.map((extension) => {
              if (extension.id === "agentSetup") {
                return (
                  <button
                    key={extension.id}
                    type="button"
                    className="release-act__card"
                    data-extension="agentSetup"
                    onClick={onOpenAgentSetup}
                  >
                    <span className="release-act__card-icon" aria-hidden="true">
                      <Bot size={16} />
                    </span>
                    <span className="release-act__card-body">
                      <span className="release-act__card-title">
                        {text.agentSetupTitle}
                        {agentSetupDone && (
                          <span className="release-act__done-badge">
                            <Check size={11} aria-hidden="true" />
                            {text.agentSetupDone}
                          </span>
                        )}
                      </span>
                      <span className="release-act__card-desc">{text.agentSetupDesc}</span>
                    </span>
                    <span className="release-act__card-action">
                      {agentSetupDone ? text.agentSetupActionAgain : text.agentSetupAction}
                      <ChevronRight size={14} aria-hidden="true" />
                    </span>
                  </button>
                );
              }
              if (extension.id === "mail") {
                return (
                  <button
                    key={extension.id}
                    type="button"
                    className="release-act__card"
                    data-extension="mail"
                    onClick={() => onLeaveForSettings("mail")}
                  >
                    <span className="release-act__card-icon" aria-hidden="true">
                      <Mail size={16} />
                    </span>
                    <span className="release-act__card-body">
                      <span className="release-act__card-title">{text.mailTitle}</span>
                      <span className="release-act__card-desc">{text.mailDesc}</span>
                    </span>
                    <span className="release-act__card-action">
                      {text.mailAction}
                      <ChevronRight size={14} aria-hidden="true" />
                    </span>
                  </button>
                );
              }
              return null;
            })}
          </div>
        </section>
      )}
      <section className="release-act__find-later" aria-label={text.findLater}>
        <h2 className="release-act__section-title">{text.findLater}</h2>
        <ul>
          {ways.map(([Icon, way]) => (
            <li key={way}>
              <Icon size={14} strokeWidth={1.75} aria-hidden="true" />
              <span>{way}</span>
            </li>
          ))}
        </ul>
      </section>
      <div className="release-act__bottom">
        <button className="onboarding-release__link" type="button" onClick={() => onLeaveForSettings()}>
          <Settings size={15} aria-hidden="true" />
          {text.openSettings}
        </button>
      </div>
    </>
  );
}
