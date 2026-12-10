import { useEffect } from "react";
import { saveTranslationCustomAddress } from "./api";

const ADDRESS_SETTLE_MS = 400;
let handedToRust: string | undefined;

export function useAiServiceSync(customBaseUrl: string) {
  useEffect(() => {
    const address = customBaseUrl.trim();
    if (address === handedToRust) return;
    const timer = window.setTimeout(() => {
      handedToRust = address;
      saveTranslationCustomAddress(address).catch(() => {
        if (handedToRust === address) handedToRust = undefined;
      });
    }, handedToRust === undefined ? 0 : ADDRESS_SETTLE_MS);
    return () => window.clearTimeout(timer);
  }, [customBaseUrl]);
}
