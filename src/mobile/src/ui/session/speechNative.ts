import { requireOptionalNativeModule } from "expo";
import * as Haptics from "expo-haptics";
import type { ExpoSpeechRecognitionModule } from "expo-speech-recognition";
import { Platform } from "react-native";
import { isDemoMode, onDemoModeChange } from "../../core/demoGuard.ts";
import { readJson, writeJson } from "../../core/storage.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { pickRecognitionMode, type VoiceErrorKind, type VoiceLocale } from "./voiceText.ts";

const CLOUD_CONSENT_KEY = "fuyu.voiceCloudConsent.v1";

type SpeechModule = typeof ExpoSpeechRecognitionModule;

let cachedModule: SpeechModule | null | undefined;
let consentMemory: boolean | null = null;
let demoConsentMemory = false;

onDemoModeChange(() => {
  demoConsentMemory = false;
});

export type SpeechAccessResult =
  | { status: "ready"; onDevice: boolean }
  | { status: "needs-consent" }
  | { status: "error"; error: VoiceErrorKind };

export function getSpeechModule(): SpeechModule | null {
  if (Platform.OS === "web") return null;
  if (cachedModule !== undefined) return cachedModule;
  try {
    const mod = requireOptionalNativeModule<SpeechModule>("ExpoSpeechRecognition");
    cachedModule = mod && typeof mod.start === "function" ? mod : null;
  } catch {
    cachedModule = null;
  }
  return cachedModule;
}

export function isVoiceAvailable(): boolean {
  return getSpeechModule() !== null;
}

export function triggerVoiceHaptic(kind: "start" | "stop" | "cancel" | "error"): void {
  if (Platform.OS === "web") return;
  try {
    if (kind === "start") void Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Light).catch(() => undefined);
    else if (kind === "stop") void Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Medium).catch(() => undefined);
    else if (kind === "cancel") void Haptics.selectionAsync().catch(() => undefined);
    else void Haptics.notificationAsync(Haptics.NotificationFeedbackType.Warning).catch(() => undefined);
  } catch {
    return;
  }
}

export async function hasCloudSpeechConsent(): Promise<boolean> {
  if (isDemoMode()) return demoConsentMemory;
  if (consentMemory === true) return true;
  try {
    const stored = await readJson<boolean>(CLOUD_CONSENT_KEY);
    if (stored === true) {
      consentMemory = true;
      return true;
    }
  } catch {
    return false;
  }
  return false;
}

export async function grantCloudSpeechConsent(): Promise<void> {
  if (isDemoMode()) {
    demoConsentMemory = true;
    return;
  }
  consentMemory = true;
  try {
    await writeJson(CLOUD_CONSENT_KEY, true);
  } catch {
    return;
  }
}

export async function requestSpeechAccess(locale: VoiceLocale): Promise<SpeechAccessResult> {
  const mod = getSpeechModule();
  if (!mod) return { status: "error", error: "no-service" };
  try {
    if (typeof mod.isRecognitionAvailable === "function" && !mod.isRecognitionAvailable()) {
      return { status: "error", error: "no-service" };
    }
    if (Platform.OS === "android" && typeof mod.getSpeechRecognitionServices === "function") {
      const services = mod.getSpeechRecognitionServices();
      if (Array.isArray(services) && services.length === 0) return { status: "error", error: "no-service" };
    }
    const permission = await mod.requestPermissionsAsync();
    if (!permission?.granted) return { status: "error", error: "permission" };
    let supportsOnDevice = false;
    try {
      supportsOnDevice = typeof mod.supportsOnDeviceRecognition === "function" && Boolean(mod.supportsOnDeviceRecognition());
    } catch {
      supportsOnDevice = false;
    }
    let installedLocales: string[] | null = null;
    if (supportsOnDevice && typeof mod.getSupportedLocales === "function") {
      try {
        const supported = await mod.getSupportedLocales({});
        installedLocales = Array.isArray(supported?.installedLocales) ? supported.installedLocales : null;
      } catch {
        installedLocales = null;
      }
    }
    const mode = pickRecognitionMode({ supportsOnDevice, installedLocales, locale });
    if (mode === "cloud") {
      const consented = await hasCloudSpeechConsent();
      if (!consented) return { status: "needs-consent" };
    }
    return { status: "ready", onDevice: mode === "on-device" };
  } catch {
    return { status: "error", error: "unknown" };
  }
}

export function voiceErrorTextKey(error: VoiceErrorKind, hasPreservedText: boolean): TextKey {
  switch (error) {
    case "permission":
      return "voiceErrPermission";
    case "no-speech":
      return "voiceErrNoSpeech";
    case "network":
      return "voiceErrNetwork";
    case "no-service":
      return "voiceErrNoService";
    case "language":
      return "voiceErrLanguage";
    case "limit":
      return hasPreservedText ? "voiceErrLimit" : "voiceErrLimitEmpty";
    case "interrupted":
      return hasPreservedText ? "voiceErrInterrupted" : "voiceErrInterruptedEmpty";
    case "busy":
      return "voiceErrBusy";
    case "unknown":
      return "voiceErrUnknown";
  }
}
