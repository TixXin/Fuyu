import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { isMacOS } from "../../../lib/platform";
import { getIslandTopInset } from "../../../lib/settings/api";

export function useIslandTopInset() {
  const [inset, setInset] = useState(isMacOS);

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
  }, []);

  return isMacOS || inset;
}
