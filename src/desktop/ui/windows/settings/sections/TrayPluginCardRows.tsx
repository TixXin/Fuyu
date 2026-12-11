import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "../../../i18n";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { getTrayMenuState } from "../../tray-menu/api";
import { toggleTrayPluginCard, type TrayPluginCard } from "../../tray-menu/pluginCards";
import { TRAY_PLUGIN_CARDS_KEY, loadTrayPluginCards, saveTrayPluginCards } from "../../tray-menu/storage";

function useTrayPluginCards() {
  const [cards, setCards] = useState<TrayPluginCard[]>([]);
  const refresh = useCallback(() => {
    void getTrayMenuState().then((state) => setCards(Array.isArray(state?.cards) ? state.cards : []), (error: unknown) => console.error("Failed to read the plugin cards of the tray card", error));
  }, []);
  useEffect(() => {
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [refresh]);
  return cards;
}

export function TrayPluginCardRows({ trayIconVisible }: { trayIconVisible: boolean }) {
  const text = useTranslation().settings.layout;
  const cards = useTrayPluginCards();
  const [enabled, setEnabled] = useState(loadTrayPluginCards);

  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key === TRAY_PLUGIN_CARDS_KEY || event.key === null) setEnabled(loadTrayPluginCards());
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  return cards.map((item) => (
    <SettingsToggleRow
      key={item.plugin}
      title={text.trayPluginCard(item.name)}
      hint={text.trayPluginCardHint}
      description={trayIconVisible ? undefined : text.trayCardOffHint}
      checked={enabled.includes(item.plugin)}
      disabled={!trayIconVisible}
      indent
      searchable={false}
      onChange={(on) => {
        const next = toggleTrayPluginCard(enabled, item.plugin, on);
        setEnabled(next);
        saveTrayPluginCards(next);
      }}
    />
  ));
}
