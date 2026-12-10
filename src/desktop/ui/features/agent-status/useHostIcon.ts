import { useEffect, useState } from "react";
import { setBoundedMap, touchBoundedMap } from "../../lib/boundedCache";
import { getAgentHostIcon } from "./api";

const ICON_CACHE_LIMIT = 64;
const icons = new Map<string, Promise<string | null>>();

function loadIcon(exe: string) {
  let icon = touchBoundedMap(icons, exe);
  if (!icon) {
    icon = getAgentHostIcon(exe).catch((error: unknown) => {
      console.error("Failed to load a session host icon", error);
      return null;
    });
    setBoundedMap(icons, exe, icon, ICON_CACHE_LIMIT);
  }
  return icon;
}

export function useHostIcon(exe: string | null) {
  const [loaded, setLoaded] = useState<{ exe: string; url: string | null } | null>(null);

  useEffect(() => {
    if (!exe) return;
    let cancelled = false;
    void loadIcon(exe).then((url) => {
      if (!cancelled) setLoaded({ exe, url });
    });
    return () => {
      cancelled = true;
    };
  }, [exe]);

  return exe && loaded?.exe === exe ? loaded.url : null;
}
