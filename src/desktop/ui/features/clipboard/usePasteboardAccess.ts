import { useEffect, useState } from "react";
import { isMacOS } from "../../lib/platform";
import { getPasteboardAccess, type PasteboardAccess } from "../../lib/system-permissions/api";
import { listenClipboardPopupOpened } from "./api";

export function usePasteboardAccess(): PasteboardAccess | null {
  const [access, setAccess] = useState<PasteboardAccess | null>(null);
  useEffect(() => {
    if (!isMacOS) return;
    let alive = true;
    const read = () => {
      void getPasteboardAccess()
        .then((value) => {
          if (alive) setAccess(value);
        })
        .catch((error: unknown) => console.error("Failed to read the clipboard access setting", error));
    };
    read();
    window.addEventListener("focus", read);
    let unlisten: (() => void) | null = null;
    void listenClipboardPopupOpened(read)
      .then((stop) => {
        if (alive) unlisten = stop;
        else stop();
      })
      .catch((error: unknown) => console.error("Failed to listen for clipboard open events", error));
    return () => {
      alive = false;
      window.removeEventListener("focus", read);
      unlisten?.();
    };
  }, []);
  return access;
}
