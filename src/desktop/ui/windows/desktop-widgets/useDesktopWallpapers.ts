import { useEffect, useState } from "react";
import { getWallpapers, listenWallpaperChanged, type Wallpapers } from "../../lib/settings/api";
import { pruneWallpaperImages, type ImageSize } from "../../lib/theme/wallpaperSlice";
import { samplePixels, type PixelSample } from "../island/wallpaperFrost";

export type DesktopWallpaperImage = ImageSize & { sample: PixelSample | null };

function readSample(image: HTMLImageElement): PixelSample | null {
  try {
    return samplePixels(image, image.naturalWidth, image.naturalHeight);
  } catch {
    return null;
  }
}

export function useDesktopWallpapers(needed: boolean): {
  wallpapers: Wallpapers | null;
  sizes: ReadonlyMap<string, DesktopWallpaperImage>;
} {
  const [wallpapers, setWallpapers] = useState<Wallpapers | null>(null);
  const [sizes, setSizes] = useState<Map<string, DesktopWallpaperImage>>(() => new Map());

  useEffect(() => {
    if (!needed) return;
    let alive = true;
    let stop: (() => void) | null = null;
    const load = () => {
      void getWallpapers()
        .then((next) => {
          if (alive) setWallpapers(next);
        })
        .catch(() => undefined);
    };
    load();
    void listenWallpaperChanged(load)
      .then((unlisten) => {
        if (alive) stop = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      stop?.();
    };
  }, [needed]);

  useEffect(() => {
    if (!needed || !wallpapers) {
      setSizes((prev) => (prev.size === 0 ? prev : new Map()));
      return;
    }
    let alive = true;
    const sources = new Set<string>();
    for (const mon of wallpapers.monitors) {
      if (mon.image) sources.add(mon.image);
    }
    setSizes((prev) => pruneWallpaperImages(prev, sources));
    for (const src of sources) {
      if (sizes.has(src)) continue;
      const img = new Image();
      img.onload = () => {
        if (!alive || img.naturalWidth <= 0 || img.naturalHeight <= 0) return;
        const loaded = { width: img.naturalWidth, height: img.naturalHeight, sample: readSample(img) };
        setSizes((prev) => {
          if (prev.has(src)) return prev;
          const next = new Map(prev);
          next.set(src, loaded);
          return next;
        });
      };
      img.src = src;
    }
    return () => {
      alive = false;
    };
  }, [needed, sizes, wallpapers]);

  return { wallpapers, sizes };
}
