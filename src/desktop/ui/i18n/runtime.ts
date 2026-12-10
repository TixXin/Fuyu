import { createContext, createElement, useCallback, useContext, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import { devTranslations } from "./devFallback.ts";
import { errorText } from "./nativeError.ts";
import type { LocaleCode, Translations } from "./types";

export const LOCALE_STORAGE_KEY = "fuyu-locale";

export const LOCALE_LABELS: Record<LocaleCode, string> = {
  "zh-CN": "简体中文",
  en: "English",
};

export const LOCALE_CODES: LocaleCode[] = ["zh-CN", "en"];

export const FALLBACK_LOCALE: LocaleCode = "zh-CN";

export function isLocaleCode(value: unknown): value is LocaleCode {
  return typeof value === "string" && Object.prototype.hasOwnProperty.call(LOCALE_LABELS, value);
}

export function detectLocale(languages: readonly string[]): LocaleCode {
  for (const candidate of languages) {
    const normalized = candidate.toLowerCase();
    const supported = LOCALE_CODES.find((code) => code.toLowerCase() === normalized);
    if (supported) return supported;
    const base = normalized.split("-")[0];
    if (base === "zh") return "zh-CN";
    if (isLocaleCode(base)) return base;
  }
  return FALLBACK_LOCALE;
}

export function loadLocale(): LocaleCode {
  try {
    const stored = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    if (isLocaleCode(stored)) return stored;
  } catch {
  }
  return detectLocale([...(navigator.languages ?? []), navigator.language]);
}

export function saveLocale(locale: LocaleCode) {
  try {
    window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  } catch {
  }
}

type LoadedSlices = {
  dictionary: Translations;
  hasSettings: boolean;
  hasOnboarding: boolean;
  partial?: boolean;
};

const loaded = new Map<LocaleCode, LoadedSlices>();
let loadedRevision = 0;
const loadedListeners = new Set<() => void>();

function subscribeLoaded(listener: () => void) {
  loadedListeners.add(listener);
  return () => {
    loadedListeners.delete(listener);
  };
}

function needsSettingsSlice(windowKind: string | null): boolean {
  if (windowKind === "settings" || windowKind === "onboarding" || windowKind === "plugin-try") return true;
  for (const entry of loaded.values()) {
    if (entry.hasSettings) return true;
  }
  return false;
}

function needsOnboardingSlice(windowKind: string | null): boolean {
  if (windowKind === null || windowKind === "onboarding") return true;
  for (const entry of loaded.values()) {
    if (entry.hasOnboarding) return true;
  }
  return false;
}

export function hasLoadedI18n(locale: LocaleCode, windowKind: string | null): boolean {
  const entry = loaded.get(locale);
  if (!entry) return loaded.size === 0 && Boolean(devTranslations);
  if (entry.partial) return false;
  if (needsSettingsSlice(windowKind) && !entry.hasSettings) return false;
  if (needsOnboardingSlice(windowKind) && !entry.hasOnboarding) return false;
  return true;
}

export async function preloadScreenshotI18n(locale: LocaleCode): Promise<Translations> {
  const existing = loaded.get(locale);
  if (existing) return existing.dictionary;
  const [screenshotMod, commonMod] = await Promise.all([
    import("./sections/screenshot.ts"),
    import("./sections/common.ts"),
  ]);
  const key = locale === "en" ? "en" : "zhCN";
  const dictionary = {
    common: commonMod[key],
    screenshot: screenshotMod[key],
    errors: {
      codes: {},
      withDetail: (text: string, detail: string) => `${text} (${detail})`,
    },
  } as unknown as Translations;
  if (!loaded.has(locale)) {
    loaded.set(locale, { dictionary, hasSettings: false, hasOnboarding: false, partial: true });
    loadedRevision += 1;
    loadedListeners.forEach((listener) => listener());
  }
  return loaded.get(locale)?.dictionary ?? dictionary;
}

async function loadCore(locale: LocaleCode): Promise<Translations> {
  if (locale === "en") return (await import("./locales/core-en.ts")).coreEn;
  return (await import("./locales/core-zh-CN.ts")).coreZhCN;
}

async function loadSettingsSlice(locale: LocaleCode) {
  if (locale === "en") return import("./locales/settings-en.ts");
  return import("./locales/settings-zh-CN.ts");
}

async function loadOnboardingSlice(locale: LocaleCode) {
  if (locale === "en") return import("./locales/onboarding-en.ts");
  return import("./locales/onboarding-zh-CN.ts");
}

export async function preloadI18n(locale: LocaleCode, windowKind: string | null): Promise<Translations> {
  const existing = loaded.get(locale);
  const fullExisting = existing && !existing.partial ? existing : undefined;
  const wantSettings = needsSettingsSlice(windowKind);
  const wantOnboarding = needsOnboardingSlice(windowKind);
  const [base, settingsMod, onboardingMod] = await Promise.all([
    fullExisting ? Promise.resolve(fullExisting.dictionary) : loadCore(locale),
    wantSettings && !fullExisting?.hasSettings ? loadSettingsSlice(locale) : Promise.resolve(null),
    wantOnboarding && !fullExisting?.hasOnboarding ? loadOnboardingSlice(locale) : Promise.resolve(null),
  ]);
  const dictionary: Translations = {
    ...base,
    ...(settingsMod ? { settings: settingsMod.settings, sync: settingsMod.sync } : {}),
    ...(onboardingMod ? { onboarding: onboardingMod.onboarding } : {}),
  };
  loaded.set(locale, {
    dictionary,
    hasSettings: Boolean(fullExisting?.hasSettings || settingsMod),
    hasOnboarding: Boolean(fullExisting?.hasOnboarding || onboardingMod),
  });
  loadedRevision += 1;
  loadedListeners.forEach((listener) => listener());
  return dictionary;
}

export function getLoadedI18n(locale: LocaleCode): Translations | undefined {
  return loaded.get(locale)?.dictionary;
}

function resolveDictionary(locale: LocaleCode): Translations {
  const direct = loaded.get(locale)?.dictionary;
  if (direct) return direct;
  if (loaded.size === 0 && devTranslations) return devTranslations[locale] ?? devTranslations[FALLBACK_LOCALE];
  const fallback = loaded.get(FALLBACK_LOCALE)?.dictionary ?? devTranslations?.[locale] ?? devTranslations?.[FALLBACK_LOCALE];
  if (fallback) return fallback;
  throw new Error(`Translations for ${locale} were used before preloadI18n completed`);
}

function currentWindowKind(): string | null {
  return typeof window === "undefined" ? null : new URLSearchParams(window.location.search).get("window");
}

const TranslationContext = createContext<Translations | null>(null);
const LocaleContext = createContext<{ locale: LocaleCode; setLocale: (locale: LocaleCode) => void }>({
  locale: FALLBACK_LOCALE,
  setLocale: () => {},
});

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, updateLocale] = useState<LocaleCode>(loadLocale);
  useSyncExternalStore(subscribeLoaded, () => loadedRevision, () => loadedRevision);
  const switchLocale = useCallback((next: LocaleCode) => {
    const kind = currentWindowKind();
    if (hasLoadedI18n(next, kind)) {
      updateLocale(next);
      return;
    }
    void preloadI18n(next, kind)
      .then(() => updateLocale(next))
      .catch((error: unknown) => console.error("Failed to load locale", error));
  }, []);
  const setLocale = useCallback((next: LocaleCode) => {
    if (!isLocaleCode(next)) return;
    saveLocale(next);
    switchLocale(next);
  }, [switchLocale]);
  const value = useMemo(() => ({ locale, setLocale }), [locale, setLocale]);

  useEffect(() => { document.documentElement.lang = locale; }, [locale]);
  useEffect(() => {
    const syncLocale = (event: StorageEvent) => {
      if (event.key === LOCALE_STORAGE_KEY || event.key === null) switchLocale(loadLocale());
    };
    window.addEventListener("storage", syncLocale);
    return () => window.removeEventListener("storage", syncLocale);
  }, [switchLocale]);

  return createElement(LocaleContext.Provider, { value },
    createElement(TranslationContext.Provider, { value: resolveDictionary(locale) }, children));
}

export function useLocale() {
  return useContext(LocaleContext);
}

export function useTranslation(): Translations {
  return useContext(TranslationContext) ?? resolveDictionary(FALLBACK_LOCALE);
}

export function useErrorText() {
  const t = useTranslation();
  return useCallback((error: unknown) => errorText(error, t), [t]);
}
