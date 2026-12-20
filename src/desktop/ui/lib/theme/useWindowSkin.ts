import { useEffect, useState, useSyncExternalStore } from "react";
import { STORAGE_KEY, loadSettings } from "../settings/storage";
import type { IslandSettings, UiSkin } from "../settings/types";

type SkinInput = UiSkin | Pick<IslandSettings, "uiSkin">;

const skinListeners = new Set<() => void>();

const resolveSkin = (input: SkinInput): UiSkin => (typeof input === "string" ? input : input.uiSkin);

const readDocumentSkin = (): UiSkin =>
  typeof document !== "undefined" && document.documentElement.dataset.skin === "onyx" ? "onyx" : "default";

const notifySkinListeners = () => {
  for (const listener of skinListeners) listener();
};

export function applyDocumentSkin(skin: UiSkin) {
  if (skin === "onyx") {
    document.documentElement.dataset.skin = "onyx";
  } else {
    delete document.documentElement.dataset.skin;
  }
  notifySkinListeners();
}

function subscribeSkin(callback: () => void) {
  skinListeners.add(callback);
  const observer = typeof MutationObserver !== "undefined" && typeof document !== "undefined"
    ? new MutationObserver(callback)
    : null;
  observer?.observe(document.documentElement, { attributes: true, attributeFilter: ["data-skin"] });
  return () => {
    skinListeners.delete(callback);
    observer?.disconnect();
  };
}

export function useUiSkin(): UiSkin {
  return useSyncExternalStore(subscribeSkin, readDocumentSkin, () => "default");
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
      notifySkinListeners();
    };
  }, [skin]);
}
