import { useCallback, useState } from "react";
import { loadSettingsLayout, saveSettingsLayout, type SettingsLayout } from "./storage";

export function useSettingsLayout(): [SettingsLayout, (layout: SettingsLayout) => void] {
  const [layout, setLayout] = useState<SettingsLayout>(loadSettingsLayout);
  const choose = useCallback((next: SettingsLayout) => {
    saveSettingsLayout(next);
    setLayout(next);
  }, []);
  return [layout, choose];
}
