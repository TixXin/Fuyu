import { useCallback, useEffect, useState } from "react";

const RETRY_MS = [3_000, 10_000, 30_000, 60_000, 120_000];

export function useRetriedImage(src: string | null): { broken: boolean; onError: () => void } {
  const [brokenSrc, setBrokenSrc] = useState<string | null>(null);
  const broken = src !== null && brokenSrc === src;

  useEffect(() => {
    if (!broken) return;
    let timer = 0;
    let stopped = false;
    const attempt = (index: number) => {
      if (index >= RETRY_MS.length) return;
      timer = window.setTimeout(() => {
        const image = new Image();
        image.onload = () => !stopped && setBrokenSrc(null);
        image.onerror = () => !stopped && attempt(index + 1);
        image.src = src;
      }, RETRY_MS[index]);
    };
    attempt(0);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [broken, src]);

  return { broken, onError: useCallback(() => setBrokenSrc(src), [src]) };
}
