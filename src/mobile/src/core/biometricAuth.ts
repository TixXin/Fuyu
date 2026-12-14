import { requireOptionalNativeModule } from "expo";
import type { LocalAuthenticationOptions, LocalAuthenticationResult } from "expo-local-authentication";
import { Platform } from "react-native";
import { createBiometricGrace, type BiometricAvailability } from "../ui/approvals/biometricGate.ts";
import { storedChoice } from "./storedChoice.ts";

type NativeLocalAuth = {
  hasHardwareAsync: () => Promise<boolean>;
  isEnrolledAsync: () => Promise<boolean>;
  authenticateAsync: (options?: LocalAuthenticationOptions) => Promise<LocalAuthenticationResult>;
};

const STORAGE_KEY = "fuyu.biometricApproval.v1";

const enabledChoice = storedChoice<"on" | "off">(STORAGE_KEY, (value) => (value === "on" ? "on" : "off"));
const grace = createBiometricGrace();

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
  isEnabled(): boolean {
    return enabledChoice.get() === "on";
  },
  useEnabled(): boolean {
    return enabledChoice.useValue() === "on";
  },
  async setEnabled(on: boolean): Promise<void> {
    await enabledChoice.set(on ? "on" : "off");
  },
  isGraceValid(): boolean {
    return grace.isValid();
  },
  markVerified(): void {
    grace.markVerified();
  },
  invalidate(): void {
    grace.invalidate();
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
