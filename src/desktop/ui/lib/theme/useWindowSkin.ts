import { useEffect, useState } from "react";
import { STORAGE_KEY, loadSettings } from "../settings/storage";
import type { IslandSettings, UiSkin } from "../settings/types";

type SkinInput = UiSkin | Pick<IslandSettings, "uiSkin">;

const resolveSkin = (input: SkinInput): UiSkin => (typeof input === "string" ? input : input.uiSkin);

export function applyDocumentSkin(skin: UiSkin) {
  if (skin === "onyx") {
    document.documentElement.dataset.skin = "onyx";
  } else {
    delete document.documentElement.dataset.skin;
  }
}

export function useWindowSkin(input?: SkinInput) {
  const [stored, setStored] = useState<UiSkin>(() => loadSettings().uiSkin);
  const reads = input === undefined;

  useEffect(() => {
    if (!reads) return;
    const sync = (event: StorageEvent) => {
      if (event.key === STORAGE_KEY) setStored(loadSettings().uiSkin);
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, [reads]);

  const skin = input === undefined ? stored : resolveSkin(input);

  useEffect(() => {
    applyDocumentSkin(skin);
    return () => {
      delete document.documentElement.dataset.skin;
    };
  }, [skin]);
}
