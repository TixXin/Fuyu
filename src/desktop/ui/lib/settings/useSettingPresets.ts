import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "../../i18n";
import { carriedJellyfishStyle, createPresetId, LEGACY_DEFAULT_PRESET_NAMES, isDefaultSettingPreset, mergeWithDefaultSettingPresets, withPresetFrom } from "./settings";
import { loadSettingPresets, saveSettingPresets, SETTINGS_PRESETS_STORAGE_KEY } from "./storage";
import { saveThemeFile } from "./api";
import { buildTheme, parseTheme, themeFileName, type ThemeProblem } from "../theme/theme.ts";
import type { IslandPreset, IslandSettings } from "./types";

export function useSettingPresets(
  settings: IslandSettings,
  onSettingsChange: (settings: IslandSettings) => void,
) {
  const t = useTranslation();
  const [presets, setPresets] = useState<IslandPreset[]>(() =>
    loadSettingPresets(t),
  );

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === null || event.key === SETTINGS_PRESETS_STORAGE_KEY) setPresets(loadSettingPresets(t));
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [t]);

  const changePresets = useCallback((edit: (current: IslandPreset[]) => IslandPreset[]) => {
    const next = edit(loadSettingPresets(t));
    saveSettingPresets(next);
    setPresets(next);
  }, [t]);

  const saveSettingsPreset = useCallback(() => {
    changePresets((currentPresets) => {
      const customPresetCount = currentPresets.filter(
        (preset) => !preset.isDefault && !isDefaultSettingPreset(preset.id),
      ).length;
      const preset: IslandPreset = {
        id: createPresetId(),
        name: t.settings.presets.defaultName(customPresetCount + 1),
        settings,
        jellyfishStyle: settings.jellyfishStyle,
        createdAt: Date.now(),
        isDefault: false,
      };

      return mergeWithDefaultSettingPresets([preset, ...currentPresets]);
    });
  }, [changePresets, settings, t]);

  const applySettingsPreset = useCallback(
    (presetId: string) => {
      const preset = presets.find((item) => item.id === presetId);

      if (preset) {
        onSettingsChange(withPresetFrom(settings, preset));
      }
    },
    [presets, settings, onSettingsChange],
  );

  const renameSettingsPreset = useCallback((presetId: string, name: string) => {
    const nextName = name.trim();

    if (
      !nextName ||
      isDefaultSettingPreset(presetId) ||
      LEGACY_DEFAULT_PRESET_NAMES.has(nextName)
    ) {
      return;
    }

    changePresets((currentPresets) =>
      currentPresets.map((preset) =>
        preset.id === presetId ? { ...preset, name: nextName } : preset,
      ),
    );
  }, [changePresets]);

  const deleteSettingsPreset = useCallback((presetId: string) => {
    if (isDefaultSettingPreset(presetId)) {
      return;
    }

    changePresets((currentPresets) =>
      currentPresets.filter((preset) => preset.id !== presetId),
    );
  }, [changePresets]);

  const exportSettingsPreset = useCallback(
    (presetId: string) => {
      const preset = presets.find((item) => item.id === presetId);
      if (!preset) return Promise.reject(new Error("No such preset."));
      const now = new Date();
      return saveThemeFile(themeFileName(now), JSON.stringify(buildTheme(preset.name, preset.settings, now, preset.jellyfishStyle), null, 2));
    },
    [presets],
  );

  const importSettingsPreset = useCallback(
    (text: string): { name: string } | { problem: ThemeProblem } => {
      const parsed = parseTheme(text, settings);
      if ("problem" in parsed) return parsed;
      const name = parsed.name && !LEGACY_DEFAULT_PRESET_NAMES.has(parsed.name) ? parsed.name : t.settings.presets.importedName;
      const preset: IslandPreset = { id: createPresetId(), name, settings: parsed.settings, ...carriedJellyfishStyle(parsed.jellyfishStyle), createdAt: Date.now(), isDefault: false };
      changePresets((currentPresets) => mergeWithDefaultSettingPresets([preset, ...currentPresets]));
      return { name };
    },
    [changePresets, settings, t],
  );

  return {
    presets,
    onSavePreset: saveSettingsPreset,
    onApplyPreset: applySettingsPreset,
    onRenamePreset: renameSettingsPreset,
    onDeletePreset: deleteSettingsPreset,
    onExportPreset: exportSettingsPreset,
    onImportPreset: importSettingsPreset,
  };
}
