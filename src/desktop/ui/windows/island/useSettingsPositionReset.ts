import { useEffect, useRef } from "react";
import { ISLAND_POSITION_RESET_STORAGE_KEY, isFreshPositionReset, keepsSettingsOnReset } from "../settings/storage";

export function useSettingsPositionReset(reset: (keepSettings: boolean) => void) {
  const resetRef = useRef(reset);

  useEffect(() => {
    resetRef.current = reset;
  }, [reset]);

  useEffect(() => {
    const handleRequest = (event: StorageEvent) => {
      if (event.key === ISLAND_POSITION_RESET_STORAGE_KEY && isFreshPositionReset(event.newValue)) {
        resetRef.current(keepsSettingsOnReset(event.newValue));
      }
    };
    window.addEventListener("storage", handleRequest);
    return () => window.removeEventListener("storage", handleRequest);
  }, []);
}
