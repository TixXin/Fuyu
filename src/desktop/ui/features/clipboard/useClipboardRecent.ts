import { useCallback, useEffect, useRef, useState } from "react";
import { copyClipboardItem, listenClipboardHistoryChanged } from "./api";
import { getClipboardRecent, type ClipboardRecent } from "./recent/api";

const EMPTY: ClipboardRecent = { conceal: false, items: [] };

export async function copyRecentClipboardItem(id: string) {
  try {
    await copyClipboardItem(id);
    return true;
  } catch (error) {
    console.error("Failed to copy clipboard history item", error);
    return false;
  }
}

export function useClipboardRecent(paused: boolean) {
  const [recent, setRecent] = useState<ClipboardRecent>(EMPTY);
  const pausedRef = useRef(paused);
  pausedRef.current = paused;
  const staleRef = useRef(false);
  const asked = useRef(0);

  const refresh = useCallback(async () => {
    const turn = ++asked.current;
    try {
      const next = await getClipboardRecent();
      if (turn === asked.current) setRecent(next);
    } catch (error) {
      staleRef.current = true;
      console.error("Failed to read recent clipboard items", error);
    }
  }, []);

  useEffect(() => {
    void refresh();
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listenClipboardHistoryChanged(() => {
      if (pausedRef.current) staleRef.current = true;
      else void refresh();
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for clipboard history changes", error));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [refresh]);

  useEffect(() => {
    if (paused || !staleRef.current) return;
    staleRef.current = false;
    void refresh();
  }, [paused, refresh]);

  return recent;
}
