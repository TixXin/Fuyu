import { useEffect, useRef, useState } from "react";
import { getWallpapers, listenWallpaperChanged, type Wallpapers } from "../../lib/settings/api";
import type { ImageSize } from "../../lib/theme/wallpaperSlice";
import { samplePixels, type PixelSample } from "../island/wallpaperFrost";

export type DesktopWallpaperImage = ImageSize & { sample: PixelSample | null };

function readSample(image: HTMLImageElement): PixelSample | null {
  try {
    return samplePixels(image, image.naturalWidth, image.naturalHeight);
  } catch {
    return null;
  }
}

function readWallpaper(source: string): Promise<DesktopWallpaperImage | null> {
  return new Promise((resolve) => {
    const image = new Image();
    image.onload = () => resolve(
      image.naturalWidth > 0 && image.naturalHeight > 0
        ? { width: image.naturalWidth, height: image.naturalHeight, sample: readSample(image) }
        : null,
    );
    image.onerror = () => resolve(null);
    image.src = source;
  });
}

type ShownWallpapers = {
  wallpapers: Wallpapers | null;
  sizes: ReadonlyMap<string, DesktopWallpaperImage>;
};

const NOTHING_SHOWN: ShownWallpapers = { wallpapers: null, sizes: new Map() };

export function useDesktopWallpapers(needed: boolean): ShownWallpapers {
  const [latest, setLatest] = useState<Wallpapers | null>(null);
  const [shown, setShown] = useState(NOTHING_SHOWN);
  const shownSizes = useRef(shown.sizes);
  shownSizes.current = shown.sizes;
  const loading = useRef(new Map<string, Promise<DesktopWallpaperImage | null>>());

  useEffect(() => {
    if (!needed) return;
    let alive = true;
    let stop: (() => void) | null = null;
    const load = () => {
      void getWallpapers()
        .then((next) => {
          if (alive) setLatest(next);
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
    if (!needed || !latest) {
      setShown(NOTHING_SHOWN);
      return;
    }
    let alive = true;
    const sizes = new Map<string, DesktopWallpaperImage>();
    const missing = new Set<string>();
    for (const { image } of latest.monitors) {
      if (!image) continue;
      const ready = shownSizes.current.get(image);
      if (ready) sizes.set(image, ready);
      else missing.add(image);
    }
    if (missing.size === 0) {
      setShown({ wallpapers: latest, sizes });
      return;
    }
    const reads = [...missing].map((source) => {
      const pending = loading.current.get(source) ?? readWallpaper(source).finally(() => loading.current.delete(source));
      loading.current.set(source, pending);
      return pending.then((image) => {
        if (image) sizes.set(source, image);
      });
    });
    void Promise.all(reads).then(() => {
      if (alive) setShown({ wallpapers: latest, sizes });
    });
    return () => {
      alive = false;
    };
  }, [latest, needed]);

  return shown;
}
