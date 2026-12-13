import { useEffect, useMemo } from "react";
import { useLocale } from "../../i18n";
import { setTrayMenuCommands } from "./api";
import { commandRows, useMenuCommands } from "./useIslandMenuCommands";

export function useTrayMenuCommands() {
  const { locale } = useLocale();
  const items = useMenuCommands("tray");
  const rows = useMemo(() => (items ? commandRows(items, locale).map(({ id, name }) => ({ id, name })) : null), [items, locale]);

  useEffect(() => {
    if (!rows) return;
    void setTrayMenuCommands(rows).catch((error: unknown) => console.error("Failed to list plugin commands on the tray card", error));
  }, [rows]);
}
