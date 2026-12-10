import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { isMacOS } from "../../lib/platform";
import { getIslandTopInset } from "../../lib/settings/api";

export function useIslandTopInset(refresh?: unknown) {
  const [inset, setInset] = useState(false);

  useEffect(() => {
    if (isMacOS || !isTauri()) return;
    let didCancel = false;
    void getIslandTopInset()
      .then((next) => {
        if (!didCancel) setInset(Boolean(next));
      })
      .catch(() => undefined);
    return () => {
      didCancel = true;
    };
  }, [refresh]);

  return !isMacOS && inset;
}
