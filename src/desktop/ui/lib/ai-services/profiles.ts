import {
  isTranslationProvider,
  type TranslationProvider,
} from "./providers.ts";
import {
  canSeeImages,
  isReasoningEffort,
  reasoningEffortOf,
  withImageModel,
  withReasoningEffort,
  type ReasoningEffort,
  type TranslationSettings,
} from "./storage.ts";

export type CustomAiProfile = {
  id: string;
  name: string;
  baseUrl: string;
  model: string;
  enabled: boolean;
  images: boolean;
  reasoningEffort: ReasoningEffort;
};

export const MAX_CUSTOM_PROFILES = 24;
const MAX_PROFILE_ID = 64;
const MAX_PROFILE_NAME = 80;
const MAX_PROFILE_URL = 500;
const MAX_PROFILE_MODEL = 200;

export function normalizeCustomProfiles(value: unknown): CustomAiProfile[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const profiles: CustomAiProfile[] = [];
  for (const raw of value) {
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) continue;
    const entry = raw as Record<string, unknown>;
    const id = typeof entry.id === "string" ? entry.id.trim().slice(0, MAX_PROFILE_ID) : "";
    if (!id || seen.has(id)) continue;
    const baseUrl = typeof entry.baseUrl === "string" ? entry.baseUrl.trim().slice(0, MAX_PROFILE_URL) : "";
    const model = typeof entry.model === "string" ? entry.model.trim().slice(0, MAX_PROFILE_MODEL) : "";
    const rawName = typeof entry.name === "string" ? entry.name.trim().slice(0, MAX_PROFILE_NAME) : "";
    const name = rawName || suggestCustomProfileName(baseUrl, model, id);
    seen.add(id);
    profiles.push({
      id,
      name,
      baseUrl,
      model,
      enabled: entry.enabled !== false,
      images: entry.images === true,
      reasoningEffort: isReasoningEffort(entry.reasoningEffort) ? entry.reasoningEffort : "default",
    });
    if (profiles.length >= MAX_CUSTOM_PROFILES) break;
  }
  return profiles;
}

export function normalizeDisabledProviders(
  value: unknown,
  activeProvider: TranslationProvider,
): TranslationProvider[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<TranslationProvider>();
  const list: TranslationProvider[] = [];
  for (const item of value) {
    if (typeof item !== "string" || !isTranslationProvider(item)) continue;
    if (item === activeProvider || seen.has(item)) continue;
    seen.add(item);
    list.push(item);
  }
  return list;
}

export function suggestCustomProfileName(baseUrl: string, model: string, fallback: string): string {
  const trimmedModel = model.trim();
  const trimmedUrl = baseUrl.trim();
  let host = "";
  if (trimmedUrl) {
    try {
      host = new URL(trimmedUrl).host;
    } catch {
      host = "";
    }
  }
  if (host && trimmedModel) return `${host} · ${trimmedModel}`.slice(0, MAX_PROFILE_NAME);
  if (trimmedModel) return trimmedModel.slice(0, MAX_PROFILE_NAME);
  if (host) return host.slice(0, MAX_PROFILE_NAME);
  return fallback.trim().slice(0, MAX_PROFILE_NAME) || "Custom";
}

export function nextCopyName(
  baseName: string,
  existingNames: readonly string[],
  copySuffix: string,
): string {
  const taken = new Set(existingNames.map((item) => item.trim().toLowerCase()));
  const root = baseName.trim() || "Custom";
  const suffix = copySuffix.trim() || "Copy";
  const first = `${root} (${suffix})`.slice(0, MAX_PROFILE_NAME);
  if (!taken.has(first.toLowerCase())) return first;
  for (let index = 2; index < 100; index += 1) {
    const candidate = `${root} (${suffix} ${index})`.slice(0, MAX_PROFILE_NAME);
    if (!taken.has(candidate.toLowerCase())) return candidate;
  }
  return `${root} (${suffix} ${existingNames.length + 1})`.slice(0, MAX_PROFILE_NAME);
}

function defaultProfileId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `ai-${crypto.randomUUID().slice(0, 8)}`;
  }
  return `ai-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

function ensureCustomEnabled(disabledProviders: readonly TranslationProvider[]): TranslationProvider[] {
  return disabledProviders.filter((item) => item !== "custom");
}

function applyProfileValues(settings: TranslationSettings, profile: CustomAiProfile): TranslationSettings {
  let next: TranslationSettings = {
    ...settings,
    provider: "custom",
    customBaseUrl: profile.baseUrl,
    models: { ...settings.models, custom: profile.model },
    activeCustomProfileId: profile.id,
    disabledProviders: ensureCustomEnabled(settings.disabledProviders),
  };
  next = withImageModel(next, "custom", profile.model, profile.images);
  next = withReasoningEffort(next, "custom", profile.model, profile.reasoningEffort);
  return next;
}

export function saveCurrentCustomProfile(
  settings: TranslationSettings,
  draftName: string,
  fallbackName: string,
  makeId: () => string = defaultProfileId,
): TranslationSettings {
  if (settings.customProfiles.length >= MAX_CUSTOM_PROFILES) return settings;
  const baseUrl = settings.customBaseUrl.trim().slice(0, MAX_PROFILE_URL);
  const model = (settings.models.custom ?? "").trim().slice(0, MAX_PROFILE_MODEL);
  if (!baseUrl && !model) return settings;
  const existingIds = new Set(settings.customProfiles.map((item) => item.id));
  let id = makeId().trim().slice(0, MAX_PROFILE_ID);
  while (!id || existingIds.has(id)) {
    id = defaultProfileId();
  }
  const name = draftName.trim().slice(0, MAX_PROFILE_NAME)
    || suggestCustomProfileName(baseUrl, model, fallbackName);
  const profile: CustomAiProfile = {
    id,
    name,
    baseUrl,
    model,
    enabled: true,
    images: canSeeImages(settings, "custom", model),
    reasoningEffort: reasoningEffortOf(settings, "custom", model),
  };
  return {
    ...settings,
    provider: "custom",
    customBaseUrl: baseUrl,
    models: { ...settings.models, custom: model },
    customProfiles: [...settings.customProfiles, profile],
    activeCustomProfileId: id,
    disabledProviders: ensureCustomEnabled(settings.disabledProviders),
  };
}

export function applyCustomProfile(
  settings: TranslationSettings,
  profileId: string,
): TranslationSettings {
  const profile = settings.customProfiles.find((item) => item.id === profileId);
  if (!profile || !profile.enabled) return settings;
  return applyProfileValues(settings, profile);
}

export function duplicateCustomProfile(
  settings: TranslationSettings,
  profileId: string,
  copySuffix: string,
  makeId: () => string = defaultProfileId,
): TranslationSettings {
  if (settings.customProfiles.length >= MAX_CUSTOM_PROFILES) return settings;
  const index = settings.customProfiles.findIndex((item) => item.id === profileId);
  if (index < 0) return settings;
  const source = settings.customProfiles[index];
  const existingIds = new Set(settings.customProfiles.map((item) => item.id));
  let id = makeId().trim().slice(0, MAX_PROFILE_ID);
  while (!id || existingIds.has(id)) {
    id = defaultProfileId();
  }
  const copy: CustomAiProfile = {
    ...source,
    id,
    name: nextCopyName(source.name, settings.customProfiles.map((item) => item.name), copySuffix),
    enabled: true,
  };
  const customProfiles = [
    ...settings.customProfiles.slice(0, index + 1),
    copy,
    ...settings.customProfiles.slice(index + 1),
  ];
  return applyProfileValues({ ...settings, customProfiles }, copy);
}

export function toggleCustomProfile(
  settings: TranslationSettings,
  profileId: string,
  enabled: boolean,
): TranslationSettings {
  const target = settings.customProfiles.find((item) => item.id === profileId);
  if (!target || target.enabled === enabled) return settings;
  const customProfiles = settings.customProfiles.map((item) =>
    item.id === profileId ? { ...item, enabled } : item,
  );
  const next: TranslationSettings = { ...settings, customProfiles };
  if (!enabled && settings.activeCustomProfileId === profileId) {
    const fallback = customProfiles.find((item) => item.enabled);
    return fallback ? applyProfileValues(next, fallback) : { ...next, activeCustomProfileId: null };
  }
  return next;
}

export function removeCustomProfile(
  settings: TranslationSettings,
  profileId: string,
): TranslationSettings {
  const customProfiles = settings.customProfiles.filter((item) => item.id !== profileId);
  if (customProfiles.length === settings.customProfiles.length) return settings;
  return {
    ...settings,
    customProfiles,
    activeCustomProfileId: settings.activeCustomProfileId === profileId ? null : settings.activeCustomProfileId,
  };
}

export function syncActiveCustomProfile(settings: TranslationSettings): TranslationSettings {
  if (settings.provider !== "custom" || !settings.activeCustomProfileId) return settings;
  const index = settings.customProfiles.findIndex((item) => item.id === settings.activeCustomProfileId);
  if (index < 0) return settings;
  const current = settings.customProfiles[index];
  const baseUrl = settings.customBaseUrl.trim().slice(0, MAX_PROFILE_URL);
  const model = (settings.models.custom ?? "").trim().slice(0, MAX_PROFILE_MODEL);
  const images = canSeeImages(settings, "custom", model);
  const reasoningEffort = reasoningEffortOf(settings, "custom", model);
  if (
    current.baseUrl === baseUrl
    && current.model === model
    && current.images === images
    && current.reasoningEffort === reasoningEffort
  ) {
    return settings;
  }
  const customProfiles = settings.customProfiles.map((item, idx) =>
    idx === index ? { ...item, baseUrl, model, images, reasoningEffort } : item,
  );
  return { ...settings, customProfiles };
}

export function isProviderEnabled(
  settings: TranslationSettings,
  provider: TranslationProvider,
): boolean {
  return !settings.disabledProviders.includes(provider);
}

export function toggleProviderEnabled(
  settings: TranslationSettings,
  provider: TranslationProvider,
  enabled: boolean,
  availableProviders: readonly TranslationProvider[],
): TranslationSettings {
  if (enabled) {
    if (!settings.disabledProviders.includes(provider)) return settings;
    return {
      ...settings,
      disabledProviders: settings.disabledProviders.filter((item) => item !== provider),
    };
  }
  if (settings.disabledProviders.includes(provider)) return settings;
  const nextDisabled = [...settings.disabledProviders, provider];
  const remaining = availableProviders.filter((item) => !nextDisabled.includes(item));
  if (remaining.length === 0) return settings;
  if (settings.provider === provider) {
    const nextProvider = remaining[0];
    return {
      ...settings,
      provider: nextProvider,
      activeCustomProfileId: nextProvider === "custom" ? settings.activeCustomProfileId : null,
      disabledProviders: nextDisabled.filter((item) => item !== nextProvider),
    };
  }
  return { ...settings, disabledProviders: nextDisabled };
}

export function filterEnabledProviderOptions<T extends { value: TranslationProvider }>(
  options: readonly T[],
  settings: TranslationSettings,
): T[] {
  return options.filter((option) => isProviderEnabled(settings, option.value) || option.value === settings.provider);
}
