import { useSyncExternalStore } from "react";

const read = () => window.devicePixelRatio || 1;

function subscribe(onChange: () => void) {
  let query: MediaQueryList | null = null;
  const changed = () => {
    watch();
    onChange();
  };
  const watch = () => {
    query?.removeEventListener("change", changed);
    query = window.matchMedia(`(resolution: ${read()}dppx)`);
    query.addEventListener("change", changed);
  };
  watch();
  return () => query?.removeEventListener("change", changed);
}

export function useDevicePixelRatio(): number {
  return useSyncExternalStore(subscribe, read);
}
