import assert from "node:assert/strict";
import test from "node:test";
import {
  applyCustomProfile,
  duplicateCustomProfile,
  filterEnabledProviderOptions,
  isProviderEnabled,
  MAX_CUSTOM_PROFILES,
  nextCopyName,
  normalizeCustomProfiles,
  normalizeDisabledProviders,
  removeCustomProfile,
  saveCurrentCustomProfile,
  suggestCustomProfileName,
  syncActiveCustomProfile,
  toggleCustomProfile,
  toggleProviderEnabled,
} from "../../../src/desktop/ui/lib/ai-services/profiles.ts";
import { TRANSLATION_PROVIDERS } from "../../../src/desktop/ui/lib/ai-services/providers.ts";
import {
  canSeeImages,
  DEFAULT_SETTINGS,
  normalizeTranslationSettings,
  reasoningEffortOf,
  withImageModel,
  withReasoningEffort,
} from "../../../src/desktop/ui/lib/ai-services/storage.ts";

test("custom profiles save, duplicate with unique copy names, sync edits, toggle, and remove", () => {
  let seq = 0;
  const nextId = () => `p-${++seq}`;
  let settings = {
    ...DEFAULT_SETTINGS,
    provider: "custom",
    customBaseUrl: "https://relay.example.com/v1",
    models: { custom: "gpt-4.1-mini" },
  };
  settings = withImageModel(settings, "custom", "gpt-4.1-mini", true);
  settings = withReasoningEffort(settings, "custom", "gpt-4.1-mini", "low");

  settings = saveCurrentCustomProfile(settings, "Relay Fast", "Custom", nextId);
  assert.equal(settings.customProfiles.length, 1);
  assert.equal(settings.activeCustomProfileId, "p-1");
  assert.deepEqual(settings.customProfiles[0], {
    id: "p-1",
    name: "Relay Fast",
    baseUrl: "https://relay.example.com/v1",
    model: "gpt-4.1-mini",
    enabled: true,
    images: true,
    reasoningEffort: "low",
  });

  settings = duplicateCustomProfile(settings, "p-1", "副本", nextId);
  assert.equal(settings.customProfiles.length, 2);
  assert.equal(settings.activeCustomProfileId, "p-2");
  assert.equal(settings.customProfiles[1].name, "Relay Fast (副本)");
  assert.equal(settings.customProfiles[1].baseUrl, "https://relay.example.com/v1");
  assert.equal(settings.customProfiles[1].images, true);
  assert.equal(settings.customProfiles[1].reasoningEffort, "low");

  settings = syncActiveCustomProfile({
    ...settings,
    models: { ...settings.models, custom: "claude-sonnet-4" },
  });
  assert.equal(settings.customProfiles[1].model, "claude-sonnet-4");
  assert.equal(settings.customProfiles[0].model, "gpt-4.1-mini");

  settings = toggleCustomProfile(settings, "p-2", false);
  assert.equal(settings.customProfiles[1].enabled, false);
  assert.equal(settings.activeCustomProfileId, "p-1");
  assert.equal(settings.models.custom, "gpt-4.1-mini");
  assert.equal(canSeeImages(settings, "custom", "gpt-4.1-mini"), true);
  assert.equal(reasoningEffortOf(settings, "custom", "gpt-4.1-mini"), "low");

  const ignoredDisabled = applyCustomProfile(settings, "p-2");
  assert.equal(ignoredDisabled.activeCustomProfileId, "p-1");

  settings = toggleCustomProfile(settings, "p-2", true);
  settings = applyCustomProfile(settings, "p-2");
  assert.equal(settings.activeCustomProfileId, "p-2");
  assert.equal(settings.models.custom, "claude-sonnet-4");

  settings = removeCustomProfile(settings, "p-2");
  assert.equal(settings.customProfiles.length, 1);
  assert.equal(settings.activeCustomProfileId, null);
});

test("suggestCustomProfileName, nextCopyName, and normalization reject malformed entries and respect max cap", () => {
  assert.equal(suggestCustomProfileName("https://openrouter.ai/api/v1", "qwen3", "Fallback"), "openrouter.ai · qwen3");
  assert.equal(suggestCustomProfileName("not-a-url", "qwen3", "Fallback"), "qwen3");
  assert.equal(suggestCustomProfileName("", "", "Fallback"), "Fallback");

  assert.equal(nextCopyName("Relay", ["Relay"], "Copy"), "Relay (Copy)");
  assert.equal(nextCopyName("Relay", ["Relay", "Relay (Copy)"], "Copy"), "Relay (Copy 2)");

  const raw = Array.from({ length: MAX_CUSTOM_PROFILES + 5 }, (_, index) => ({
    id: `id-${index}`,
    name: `Profile ${index}`,
    baseUrl: "https://example.com/v1",
    model: `m-${index}`,
    enabled: index % 2 === 0,
    images: index === 0,
    reasoningEffort: index === 0 ? "high" : "invalid",
  }));
  const normalized = normalizeCustomProfiles([
    null,
    { id: "  ", name: "Blank" },
    ...raw,
    { id: "id-0", name: "Duplicate" },
  ]);
  assert.equal(normalized.length, MAX_CUSTOM_PROFILES);
  assert.equal(normalized[0].reasoningEffort, "high");
  assert.equal(normalized[1].reasoningEffort, "default");
  assert.equal(normalized[1].enabled, false);

  const restored = normalizeTranslationSettings({
    provider: "custom",
    customProfiles: [{ id: "off", name: "Disabled", baseUrl: "https://a.test/v1", model: "m", enabled: false }],
    activeCustomProfileId: "off",
    disabledProviders: ["custom", "moonshot", "Not Valid", "moonshot"],
  });
  assert.equal(restored.activeCustomProfileId, null);
  assert.deepEqual(restored.disabledProviders, ["moonshot"]);
  assert.deepEqual(normalizeDisabledProviders(["openai", "deepseek"], "openai"), ["deepseek"]);
});

test("per-provider quick toggle hides disabled providers, switches away from disabled active provider, and keeps at least one enabled", () => {
  let settings = { ...DEFAULT_SETTINGS, provider: "deepseek" };
  assert.equal(isProviderEnabled(settings, "moonshot"), true);

  settings = toggleProviderEnabled(settings, "moonshot", false, TRANSLATION_PROVIDERS);
  assert.equal(isProviderEnabled(settings, "moonshot"), false);
  const options = TRANSLATION_PROVIDERS.map((value) => ({ value, label: value }));
  assert.ok(!filterEnabledProviderOptions(options, settings).some((item) => item.value === "moonshot"));

  settings = toggleProviderEnabled(settings, "deepseek", false, TRANSLATION_PROVIDERS);
  assert.equal(isProviderEnabled(settings, "deepseek"), false);
  assert.notEqual(settings.provider, "deepseek");
  assert.equal(isProviderEnabled(settings, settings.provider), true);

  let almostAllOff = settings;
  for (const id of TRANSLATION_PROVIDERS) {
    almostAllOff = toggleProviderEnabled(almostAllOff, id, false, TRANSLATION_PROVIDERS);
  }
  const remaining = TRANSLATION_PROVIDERS.filter((id) => isProviderEnabled(almostAllOff, id));
  assert.equal(remaining.length, 1);

  settings = toggleProviderEnabled(settings, "deepseek", true, TRANSLATION_PROVIDERS);
  assert.equal(isProviderEnabled(settings, "deepseek"), true);
});
