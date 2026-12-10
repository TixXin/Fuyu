import { useEffect, useState } from "react";
import { getOcrLanguageStatus, type OcrLanguageStatus } from "./api";

export function useOcrLanguageStatus(enabled: boolean) {
  const [status, setStatus] = useState<OcrLanguageStatus | null>(null);

  useEffect(() => {
    if (!enabled) return;
    let didCancel = false;
    const read = () => {
      getOcrLanguageStatus().then(
        (next) => {
          if (!didCancel) setStatus(next);
        },
        (error: unknown) => console.error("Failed to read the text recognition languages", error),
      );
    };
    read();
    window.addEventListener("focus", read);
    return () => {
      didCancel = true;
      window.removeEventListener("focus", read);
    };
  }, [enabled]);

  return status;
}
