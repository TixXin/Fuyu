import { requireOptionalNativeModule } from "expo";
import type { LocalAuthenticationOptions, LocalAuthenticationResult } from "expo-local-authentication";
import { useSyncExternalStore } from "react";
import { Platform } from "react-native";
import {
  confirmSensitiveAction,
  createBiometricGrace,
  createBiometricSettingStore,
  type BiometricAvailability,
  type BiometricSettingSnapshot,
} from "../ui/approvals/biometricGate.ts";
import { isDemoMode, onDemoModeChange } from "./demoGuard.ts";
import { readJsonNowResult, writeJson } from "./storage.ts";

type NativeLocalAuth = {
  hasHardwareAsync: () => Promise<boolean>;
  isEnrolledAsync: () => Promise<boolean>;
  authenticateAsync: (options?: LocalAuthenticationOptions) => Promise<LocalAuthenticationResult>;
};

const STORAGE_KEY = "fuyu.biometricApproval.v1";

const settingStore = createBiometricSettingStore({
  read: () => readJsonNowResult<unknown>(STORAGE_KEY),
  write: (value) => writeJson(STORAGE_KEY, value),
  isDemo: isDemoMode,
  onDemoChange: onDemoModeChange,
});
const grace = createBiometricGrace();
let unlocked = false;

let cachedNative: NativeLocalAuth | null | undefined;
let prompting = false;

function getNativeModule(): NativeLocalAuth | null {
  if (Platform.OS === "web") return null;
  if (cachedNative !== undefined) return cachedNative;
  try {
    const mod = requireOptionalNativeModule<NativeLocalAuth>("ExpoLocalAuthentication");
    cachedNative =
      mod &&
      typeof mod.hasHardwareAsync === "function" &&
      typeof mod.isEnrolledAsync === "function" &&
      typeof mod.authenticateAsync === "function"
        ? mod
        : null;
  } catch {
    cachedNative = null;
  }
  return cachedNative;
}

export const biometricApproval = {
  hasModule(): boolean {
    return getNativeModule() !== null;
  },
  isPrompting(): boolean {
    return prompting;
  },
  isEnabled(): boolean {
    return settingStore.isEnabled();
  },
  hasReadError(): boolean {
    return settingStore.hasReadError();
  },
  useSetting(): BiometricSettingSnapshot {
    return useSyncExternalStore(settingStore.subscribe, settingStore.getSnapshot, settingStore.getSnapshot);
  },
  useEnabled(): boolean {
    return useSyncExternalStore(settingStore.subscribe, settingStore.getSnapshot, settingStore.getSnapshot).enabled;
  },
  refresh(): void {
    settingStore.refresh();
  },
  setDemoEnabled(on: boolean): void {
    settingStore.setDemoEnabled(on);
  },
  async setEnabled(on: boolean): Promise<void> {
    await settingStore.setEnabled(on);
  },
  isGraceValid(): boolean {
    return grace.isValid();
  },
  markVerified(): void {
    grace.markVerified();
    unlocked = true;
  },
  invalidate(): void {
    grace.invalidate();
    unlocked = false;
  },
  confirmAction(promptMessage: string, cancelLabel: string): Promise<boolean> {
    return confirmSensitiveAction({
      isEnabled: () => biometricApproval.hasModule() && settingStore.isEnabled(),
      isDemo: isDemoMode,
      isUnlocked: () => unlocked,
      authenticate: () => biometricApproval.authenticate(promptMessage, cancelLabel),
      markUnlocked: () => biometricApproval.markVerified(),
    });
  },
  async checkAvailability(): Promise<BiometricAvailability> {
    const mod = getNativeModule();
    if (!mod) return "unsupported";
    try {
      const hardware = await mod.hasHardwareAsync();
      if (!hardware) return "no-hardware";
      const enrolled = await mod.isEnrolledAsync();
      if (!enrolled) return "not-enrolled";
      return "ready";
    } catch {
      return "unsupported";
    }
  },
  async authenticate(promptMessage: string, cancelLabel: string): Promise<boolean> {
    const mod = getNativeModule();
    if (!mod || prompting) return false;
    prompting = true;
    try {
      const result = await mod.authenticateAsync({ promptMessage, cancelLabel });
      return Boolean(result?.success);
    } catch {
      return false;
    } finally {
      prompting = false;
    }
  },
};
