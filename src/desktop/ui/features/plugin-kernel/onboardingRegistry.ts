import type { ComponentType } from "react";
import type { Translations } from "../../i18n";
import type { IslandSettings } from "../../lib/settings/types";

export type OnboardingAgentNoticeEvent = "approval" | "question" | "yourTurn" | "done" | "failed" | "stack";

export type OnboardingSetupStepProps = {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  pushStep: number;
  onSkipPush: () => void;
};

export type OnboardingClipboardState = {
  enabled: boolean;
  winV: boolean;
  openKeys: string | null;
  setEnabled: (enabled: boolean) => void;
  setWinV: (winV: boolean) => void;
  listenOpened: (handler: () => void) => Promise<() => void>;
};

export type OnboardingClipboardHook = () => OnboardingClipboardState;
export type OnboardingFileShelfWatcher = (onFile: () => void) => () => void;
export type OnboardingAgentNoticeDispatcher = (event: OnboardingAgentNoticeEvent, seq: number, t: Translations) => Promise<unknown> | void;
export type OnboardingRemoteHostsReader = () => Promise<readonly { host: string }[]>;
export type OnboardingPushInstallExtra = ComponentType<{ hosts: readonly string[] }>;

const setupSteps = new Map<string, ComponentType<OnboardingSetupStepProps>>();
const pushInstallExtras = new Map<string, OnboardingPushInstallExtra>();
let agentNoticeDispatcher: OnboardingAgentNoticeDispatcher | null = null;
let clipboardHook: OnboardingClipboardHook | null = null;
let fileShelfWatcher: OnboardingFileShelfWatcher | null = null;
let remoteHostsReader: OnboardingRemoteHostsReader | null = null;

export function registerOnboardingSetupStep(id: string, component: ComponentType<OnboardingSetupStepProps>) {
  setupSteps.set(id, component);
  return () => {
    if (setupSteps.get(id) === component) setupSteps.delete(id);
  };
}

export function getOnboardingSetupStep(id: string): ComponentType<OnboardingSetupStepProps> | null {
  return setupSteps.get(id) ?? null;
}

export function registerOnboardingAgentNotice(dispatcher: OnboardingAgentNoticeDispatcher) {
  agentNoticeDispatcher = dispatcher;
  return () => {
    if (agentNoticeDispatcher === dispatcher) agentNoticeDispatcher = null;
  };
}

export function getOnboardingAgentNotice(): OnboardingAgentNoticeDispatcher | null {
  return agentNoticeDispatcher;
}

export function registerOnboardingClipboardHook(hook: OnboardingClipboardHook) {
  clipboardHook = hook;
  return () => {
    if (clipboardHook === hook) clipboardHook = null;
  };
}

const FALLBACK_CLIPBOARD: OnboardingClipboardState = {
  enabled: false,
  winV: false,
  openKeys: null,
  setEnabled: () => undefined,
  setWinV: () => undefined,
  listenOpened: () => Promise.resolve(() => undefined),
};

function useFallbackOnboardingClipboard(): OnboardingClipboardState {
  return FALLBACK_CLIPBOARD;
}

export function useOnboardingClipboard(): OnboardingClipboardState {
  const useRegistered = clipboardHook ?? useFallbackOnboardingClipboard;
  return useRegistered();
}

export function registerOnboardingFileShelfWatcher(watcher: OnboardingFileShelfWatcher) {
  fileShelfWatcher = watcher;
  return () => {
    if (fileShelfWatcher === watcher) fileShelfWatcher = null;
  };
}

export function getOnboardingFileShelfWatcher(): OnboardingFileShelfWatcher | null {
  return fileShelfWatcher;
}

export function registerOnboardingRemoteHosts(reader: OnboardingRemoteHostsReader) {
  remoteHostsReader = reader;
  return () => {
    if (remoteHostsReader === reader) remoteHostsReader = null;
  };
}

export function getOnboardingRemoteHosts(): OnboardingRemoteHostsReader | null {
  return remoteHostsReader;
}

export function registerOnboardingPushInstallExtra(id: string, component: OnboardingPushInstallExtra) {
  pushInstallExtras.set(id, component);
  return () => {
    if (pushInstallExtras.get(id) === component) pushInstallExtras.delete(id);
  };
}

export function getOnboardingPushInstallExtras(): readonly [string, OnboardingPushInstallExtra][] {
  return [...pushInstallExtras.entries()];
}
