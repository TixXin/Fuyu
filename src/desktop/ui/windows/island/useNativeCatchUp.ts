import { useCallback, useEffect, useRef } from "react";
import { STORAGE_KEY } from "../../lib/settings/storage";

const SETTLE_MS = 300;

export function useNativeCatchUp(reloadSettings: (() => boolean) | undefined, confirm: () => void) {
  const latest = useRef({ reloadSettings, confirm });
  latest.current = { reloadSettings, confirm };
  const timer = useRef(0);

  const catchUp = useCallback(() => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      if (latest.current.reloadSettings?.()) catchUp();
      else latest.current.confirm();
    }, SETTLE_MS);
  }, []);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === null || event.key === STORAGE_KEY) catchUp();
    };
    const onVisibility = () => {
      if (document.visibilityState === "visible") catchUp();
    };
    window.addEventListener("storage", onStorage);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.clearTimeout(timer.current);
      window.removeEventListener("storage", onStorage);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [catchUp]);

  return catchUp;
}
