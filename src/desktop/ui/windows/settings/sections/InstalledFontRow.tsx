import { useEffect, useState } from "react";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { listSystemFonts, type SystemFont } from "../../../lib/theme/api";
import { isUsableInstalledFontName } from "../../../lib/theme/fonts";

const fontLabel = (font: SystemFont) => (font.localName ? `${font.localName} · ${font.family}` : font.family);

export function InstalledFontRow({
  settings,
  onSettingsChange,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const text = useTranslation().settings.appearance.customFonts;
  const [fonts, setFonts] = useState<SystemFont[] | null>(null);

  useEffect(() => {
    let cancelled = false;
    void listSystemFonts()
      .then((list) => {
        if (!cancelled) setFonts(Array.isArray(list) ? list.filter((font) => isUsableInstalledFontName(font.family)) : []);
      })
      .catch(() => {
        if (!cancelled) setFonts([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const active = settings.fontFamily === "installed" ? settings.installedFontName : "";
  const list = fonts ?? [];
  const known = active === "" || list.some((font) => font.family === active);
  const placeholder = fonts === null ? text.installedLoading : list.length === 0 ? text.installedEmpty : text.installedPick;
  const options = [
    { value: "", label: placeholder },
    ...(known ? [] : [{ value: active, label: active }]),
    ...list.map((font) => ({ value: font.family, label: fontLabel(font) })),
  ];

  return (
    <SettingsRow
      title={text.installedRow}
      hint={text.installedHint}
      control={
        <SettingsSelect<string>
          value={active}
          options={options}
          ariaLabel={text.installedRow}
          disabled={fonts === null || (list.length === 0 && known)}
          onChange={(name) => {
            if (name) onSettingsChange({ ...settings, fontFamily: "installed", installedFontName: name });
            else if (settings.fontFamily === "installed") onSettingsChange({ ...settings, fontFamily: "system" });
          }}
        />
      }
    />
  );
}
