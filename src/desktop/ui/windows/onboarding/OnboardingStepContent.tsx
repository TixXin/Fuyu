import type { ComponentType } from "react";
import type { RecommendedBundle } from "../../lib/onboarding-bundle/recommend";
import type { IslandSettings } from "../../lib/settings/types";
import type { SystemPermissionKind } from "../../lib/system-permissions/api";
import type { OnboardingClipboardState, OnboardingSetupStepProps } from "../../features/plugin-kernel/onboardingRegistry";
import type { MarketFocusTarget, SettingsFocusSection } from "../settings/storage";
import type {
  OnboardingExtensionSpec,
  OnboardingSetupStepId,
  OnboardingStepId,
  OnboardingWhatsNewStepId,
} from "./flow";
import { HelloAct } from "./HelloAct";
import { OutfitAct } from "./OutfitAct";
import { PermissionsAct } from "./PermissionsAct";
import { PlayAct } from "./PlayAct";
import { ReleaseAct } from "./ReleaseAct";
import { ShapeAct } from "./ShapeAct";
import { WhatsNewFormsAct, WhatsNewNotesAct } from "./WhatsNewAct";
import type { OnboardingModule, PersonaAnswer } from "./personas";
import type { useOnboardingDirector } from "./useOnboardingDirector";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";

type OnboardingDirector = ReturnType<typeof useOnboardingDirector>;

export function OnboardingStepContent({
  stepId,
  settings,
  onSettingsChange,
  director,
  modules,
  answer,
  bundles,
  runtime,
  permissionKinds,
  clipboard,
  islandOpen,
  extensions,
  forceOffline,
  agentSetupDone,
  launchAtStartup,
  fromVersion,
  pushStep,
  SetupStepComponent,
  onAnswerChange,
  onModulesChange,
  onLaunchAtStartupChange,
  onOpenAgentSetup,
  onStartEmptyIsland,
  onLeaveForSettings,
  onSkipPush,
}: {
  stepId: OnboardingStepId | OnboardingWhatsNewStepId | OnboardingSetupStepId;
  settings: IslandSettings;
  onSettingsChange: (updater: IslandSettings | ((current: IslandSettings) => IslandSettings)) => void;
  director: OnboardingDirector;
  modules: ReadonlySet<OnboardingModule>;
  answer: PersonaAnswer;
  bundles: readonly RecommendedBundle[];
  runtime: OnboardingRuntimeController;
  permissionKinds: readonly SystemPermissionKind[];
  clipboard: OnboardingClipboardState;
  islandOpen: boolean;
  extensions: readonly OnboardingExtensionSpec[];
  forceOffline: boolean;
  agentSetupDone: boolean;
  launchAtStartup: boolean;
  fromVersion: string | null;
  pushStep: number;
  SetupStepComponent: ComponentType<OnboardingSetupStepProps> | null;
  onAnswerChange: (answer: PersonaAnswer) => void;
  onModulesChange: (modules: ReadonlySet<OnboardingModule>) => void;
  onLaunchAtStartupChange: (enabled: boolean) => void;
  onOpenAgentSetup: () => void;
  onStartEmptyIsland: () => void;
  onLeaveForSettings: (section?: SettingsFocusSection, market?: MarketFocusTarget) => void;
  onSkipPush: () => void;
}) {
  if (stepId === "hello") {
    return (
      <HelloAct
        settings={settings}
        onSettingsChange={onSettingsChange}
        scenes={director.scenes}
        status={director.status}
        activeScene={director.activeScene}
        currentScene={director.currentScene}
        currentDurationMs={director.currentDurationMs}
        runToken={director.runToken}
        anchorDirty={director.anchorDirty}
        onSelectScene={director.selectScene}
        onPlayGroup={director.playGroup}
        onTogglePlay={director.togglePlay}
        onRestoreAnchor={director.restoreAnchor}
      />
    );
  }
  if (stepId === "shape") {
    return (
      <ShapeAct
        settings={settings}
        onSettingsChange={onSettingsChange}
        onPreviewMotion={director.previewMotion}
        onUserInteract={director.claimUserControl}
      />
    );
  }
  if (stepId === "outfit") {
    return (
      <OutfitAct
        modules={modules}
        answer={answer}
        bundles={bundles}
        runtime={runtime}
        onAnswerChange={onAnswerChange}
        onModulesChange={onModulesChange}
        onPreviewPage={director.previewPage}
        onCollapsePreview={director.collapsePreview}
        onUserInteract={director.claimUserControl}
        onWingsPreview={director.setWingsPreview}
        onOpenMarket={() => onLeaveForSettings("pluginMarket")}
      />
    );
  }
  if (stepId === "permissions") {
    return <PermissionsAct kinds={permissionKinds} />;
  }
  if (stepId === "play") {
    return (
      <PlayAct
        settings={settings}
        modules={modules}
        clipboard={clipboard}
        islandOpen={islandOpen}
        onSettingsChange={onSettingsChange}
      />
    );
  }
  if (stepId === "release") {
    return (
      <ReleaseAct
        settings={settings}
        moduleCount={modules.size}
        extensions={extensions}
        bundles={bundles}
        personas={answer.personas}
        runtime={runtime}
        forceOffline={forceOffline}
        agentSetupDone={agentSetupDone}
        launchAtStartup={launchAtStartup}
        onLaunchAtStartupChange={onLaunchAtStartupChange}
        onOpenAgentSetup={onOpenAgentSetup}
        onStartEmptyIsland={onStartEmptyIsland}
        onLeaveForSettings={onLeaveForSettings}
      />
    );
  }
  if (stepId === "whatsNewNotes") {
    return (
      <WhatsNewNotesAct
        fromVersion={fromVersion}
        onLeaveForSettings={onLeaveForSettings}
        onDemoScene={director.selectScene}
      />
    );
  }
  if (stepId === "whatsNewForms") {
    return (
      <WhatsNewFormsAct
        fromVersion={fromVersion}
        settings={settings}
        onSettingsChange={onSettingsChange}
        onUserInteract={director.claimUserControl}
        onLeaveForSettings={onLeaveForSettings}
        onWingsPreview={director.setWingsPreview}
      />
    );
  }
  if (SetupStepComponent) {
    return (
      <SetupStepComponent
        settings={settings}
        onSettingsChange={onSettingsChange}
        pushStep={pushStep}
        onSkipPush={onSkipPush}
      />
    );
  }
  return null;
}
