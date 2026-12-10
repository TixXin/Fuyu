import { useEffect, useState } from "react";
import { setBoundedMap, touchBoundedMap } from "../../lib/boundedCache";
import { getAppIcon } from "./api";

const APP_ICON_CACHE_LIMIT = 128;
const icons = new Map<string, Promise<string | null>>();

export function useAppIcon(path: string | undefined) {
  const [icon, setIcon] = useState<string | null>(null);
  useEffect(() => {
    if (!path) {
      setIcon(null);
      return;
    }
    let cancelled = false;
    let request = touchBoundedMap(icons, path);
    if (!request) {
      request = getAppIcon(path).catch(() => null);
      setBoundedMap(icons, path, request, APP_ICON_CACHE_LIMIT);
    }
    void request.then((url) => {
      if (!cancelled) setIcon(url);
    });
    return () => {
      cancelled = true;
    };
  }, [path]);
  return icon;
}
