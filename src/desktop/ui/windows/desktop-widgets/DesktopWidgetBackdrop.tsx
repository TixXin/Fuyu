import { useEffect, useMemo, useState, type CSSProperties } from "react";
import { desktopMediaUrl, listDesktopWidgetMedia } from "./api";
import type { DesktopWidgetAppearance, DesktopWidgetMaterial, DesktopWidgetStylePreset } from "../../features/desktop-widgets/types";
import type { Wallpapers } from "../../lib/settings/api";
import { contrastFrost, sampleBox, wallpaperPlacement, type ScreenRect } from "../../lib/theme/wallpaperSlice";
import { relativeLuminance } from "../../utils/color";
import { regionLuminance } from "../island/wallpaperFrost";
import type { DesktopWallpaperImage } from "./useDesktopWallpapers";

const UNKNOWN_BACKDROP_GUARD = 0.5;

type BackdropProps = {
  material: DesktopWidgetMaterial;
  preset?: DesktopWidgetStylePreset;
  baseBgHex: string;
  appearance?: DesktopWidgetAppearance;
  visible: boolean;
  reducedMotion: boolean;
  cardRect: ScreenRect;
  wallpapers: Wallpapers | null;
  wallpaperSizes: ReadonlyMap<string, DesktopWallpaperImage>;
};

export function DesktopWidgetBackdrop({
  material,
  preset,
  baseBgHex,
  appearance,
  visible,
  reducedMotion,
  cardRect,
  wallpapers,
  wallpaperSizes,
}: BackdropProps) {
  const imageCfg = material === "image" ? appearance?.image ?? null : null;
  const grantId = imageCfg?.grantId ?? "";
  const [paths, setPaths] = useState<string[]>([]);
  const [activeIndex, setActiveIndex] = useState(0);

  useEffect(() => {
    if (!grantId) {
      setPaths([]);
      setActiveIndex(0);
      return;
    }
    let alive = true;
    void listDesktopWidgetMedia(grantId)
      .then((info) => {
        if (!alive) return;
        setPaths(info.paths);
        setActiveIndex(0);
      })
      .catch(() => {
        if (alive) setPaths([]);
      });
    return () => {
      alive = false;
    };
  }, [grantId]);

  useEffect(() => {
    if (!imageCfg || imageCfg.mode !== "folder" || paths.length <= 1 || !visible) return;
    const ms = Math.max(10, imageCfg.intervalSec) * 1000;
    const timer = window.setInterval(() => {
      setActiveIndex((prev) => {
        if (imageCfg.order === "shuffle") {
          const next = Math.floor(Math.random() * paths.length);
          return next === prev ? (prev + 1) % paths.length : next;
        }
        return (prev + 1) % paths.length;
      });
    }, ms);
    return () => window.clearInterval(timer);
  }, [imageCfg, paths.length, visible]);

  const liquidStyle = useMemo<CSSProperties | null>(() => {
    if (material !== "liquid-glass" || !wallpapers) return null;
    const placed = wallpaperPlacement(wallpapers, cardRect, (src) => wallpaperSizes.get(src) ?? null);
    if (!placed) return null;
    const blurPx = appearance?.blur ?? 24;
    if (!placed.image) {
      return { backgroundColor: placed.color };
    }
    return {
      backgroundImage: `url("${placed.image}")`,
      backgroundPosition: `${placed.target.x - cardRect.x + 24}px ${placed.target.y - cardRect.y + 24}px`,
      backgroundSize: `${placed.target.width}px ${placed.target.height}px`,
      backgroundRepeat: wallpapers.fit === "tile" ? "repeat" : "no-repeat",
      filter: `blur(${blurPx}px) saturate(165%)`,
    };
  }, [appearance?.blur, cardRect, material, wallpaperSizes, wallpapers]);

  const guard = useMemo(() => {
    if (preset !== "ios-glass") return 0;
    const placed = wallpapers
      ? wallpaperPlacement(wallpapers, cardRect, (src) => wallpaperSizes.get(src) ?? null)
      : null;
    if (!placed) return UNKNOWN_BACKDROP_GUARD;
    if (!placed.image) {
      const flat = relativeLuminance(placed.color);
      return contrastFrost({ dark: flat, bright: flat }, baseBgHex);
    }
    const sample = wallpaperSizes.get(placed.image)?.sample;
    const luminance = sample ? regionLuminance(sample, sampleBox(placed.target, cardRect)) : null;
    return luminance ? contrastFrost(luminance, baseBgHex) : UNKNOWN_BACKDROP_GUARD;
  }, [baseBgHex, cardRect, preset, wallpaperSizes, wallpapers]);

  if (material === "liquid-glass") {
    return (
      <div className="desktop-widget-backdrop desktop-widget-backdrop--glass" aria-hidden="true">
        {liquidStyle ? <div className="desktop-widget-backdrop__wallpaper" style={liquidStyle} /> : null}
        {guard > 0 ? <div className="desktop-widget-backdrop__guard" style={{ opacity: guard }} /> : null}
        <div className="desktop-widget-backdrop__glass-tint" />
        {preset === "ios-glass" ? <div className="desktop-widget-backdrop__rim" /> : null}
      </div>
    );
  }

  if (material === "image" && imageCfg && paths.length > 0) {
    const safeIndex = activeIndex % paths.length;
    const url = desktopMediaUrl(paths[safeIndex]);
    const imgStyle: CSSProperties = {
      objectFit: imageCfg.fit,
      ...(imageCfg.blur > 0 ? { filter: `blur(${imageCfg.blur}px)`, transform: "scale(1.06)" } : {}),
    };
    return (
      <div className="desktop-widget-backdrop desktop-widget-backdrop--image" data-reduced-motion={reducedMotion || undefined} aria-hidden="true">
        <img className="desktop-widget-backdrop__img" src={url} alt="" draggable={false} style={imgStyle} />
        {imageCfg.scrim > 0 ? (
          <div className="desktop-widget-backdrop__scrim" style={{ opacity: imageCfg.scrim / 100 }} />
        ) : null}
      </div>
    );
  }

  return null;
}
