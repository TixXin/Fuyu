import { useEffect, useState, type CSSProperties } from "react";
import claudeCodeIcon from "../../assets/brands/claude-code.png";
import { useTranslation } from "../../i18n";
import { AgentPagePreview } from "./AgentPagePreview";
import { glassPalette, glassPaused, glassVariables } from "../../lib/theme/glassPalette";
import { buildPanelFade } from "../../lib/theme/panelFade";
import { DEFAULT_FONT_SCALE, hexToRgba } from "../../lib/settings/settings";
import { fontScaleCssValue, isValidCustomFontId, previewFontStackFor } from "../../lib/theme/fonts";
import { ensureCustomFontLoaded, getLoadedCustomFontIds, isCustomFontLoaded, subscribeLoadedCustomFonts } from "../../lib/theme/windowFont";
import { islandInkRgb, notchLook, surfaceThemeColors } from "../../lib/theme/themeMode";
import { isLightIsland } from "../../utils/color";
import type { IslandSettings } from "../../lib/settings/types";
import { PreviewSpot, type IslandSpot, type IslandSpots } from "./PreviewSpot";
import "./IslandPreview.css";

const COLLAPSED_SPOTS: readonly IslandSpot[] = ["light", "left", "text", "right", "notch", "bar", "leftDock", "rightDock"];
const EXPANDED_SPOTS: readonly IslandSpot[] = ["panel", "tabs"];

export function IslandPreview({ settings, compact = false, notch = false, spots }: {
  settings: IslandSettings;
  compact?: boolean;
  notch?: boolean;
  spots?: IslandSpots;
}) {
  const text = useTranslation().settings.appearance.preview;
  const [pointed, setPointed] = useState<IslandSpot | null>(null);
  const [, setFontVersion] = useState(0);
  useEffect(() => subscribeLoadedCustomFonts(() => setFontVersion((value) => value + 1)), []);
  useEffect(() => {
    if (settings.fontFamily === "custom" && isValidCustomFontId(settings.customFontId) && !isCustomFontLoaded(settings.customFontId)) {
      void ensureCustomFontLoaded(settings.customFontId);
    }
  }, [settings.fontFamily, settings.customFontId]);

  const glass = settings.appearanceMode === "liquidGlass";
  const previewFont = settings.fontFamily === "pixel"
    ? null
    : previewFontStackFor(settings, getLoadedCustomFontIds());
  const previewScale = settings.fontScale !== DEFAULT_FONT_SCALE ? fontScaleCssValue(settings.fontScale) : null;
  const style = {
    "--preview-glass": settings.glassIntensity / 100,
    "--preview-radius": `${settings.islandCornerRadius}px`,
    "--preview-radius-px": settings.islandCornerRadius,
    "--preview-corner-shape": settings.islandCornerShape,
    "--preview-pulse-brightness": `${settings.pulseBrightness}%`,
    "--preview-collapsed-scale": settings.collapsedScale,
    "--preview-expanded-scale": settings.expandedScale,
    ...(previewFont ? { "--preview-font": previewFont } : {}),
    ...(previewScale ? { "--font-scale": previewScale, "--preview-font-scale": previewScale } : {}),
  } as CSSProperties;
  const paused = glassPaused(settings, { mode: "expanded", isTucked: false, quiet: false, hidden: false, reducedMotion: false });
  const panelLook = surfaceThemeColors(settings, "panel");
  const collapsedStyle = surfaceStyle(notch ? notchLook(settings) : surfaceThemeColors(settings, "collapsed"), "collapsed");
  const expandedStyle = surfaceStyle(panelLook, "expanded");
  const islandClass = [
    "island-preview__island",
    glass && "island-preview__island--glass",
    !notch && settings.marginY > 0 && "island-preview__island--detached",
  ].filter(Boolean).join(" ");
  const collapsedClass = notch ? "island-preview__island island-preview__island--collapsed island-preview__island--notch" : `${islandClass} island-preview__island--collapsed`;
  const expandedClass = `${islandClass} island-preview__island--expanded${notch && !isLightIsland(panelLook.islandBackgroundColor) ? " island-preview__island--under-notch" : ""}`;

  const spot = { spots: compact ? undefined : spots, onPoint: setPointed };
  const hint = (parts: readonly IslandSpot[]) => {
    if (!spot.spots) return null;
    const on = pointed !== null && parts.includes(pointed);
    return <span className={`preview-spot__name${on ? " preview-spot__name--on" : ""}`} aria-hidden="true">{on ? spot.spots.labels[pointed] : spot.spots.hint}</span>;
  };

  return (
    <figure
      className={`island-preview island-preview--font-${settings.fontFamily}${compact ? " island-preview--compact" : ""}${spot.spots ? " island-preview--spots" : ""}${paused ? " island-preview--glass-paused" : ""}`}
      style={style}
      aria-label={text.label}
    >
      <div className="island-preview__desktop">
        {spot.spots ? <PreviewSpot id="bar" {...spot} /> : null}
        <div className={collapsedClass} style={collapsedStyle}>
          {glass && !notch && <GlassLayers rim={settings.glassRim} />}
          <PreviewSpot id="light" {...spot}><span className="island-preview__pulse" /></PreviewSpot>
          <PreviewSpot id="left" {...spot}><img className="island-preview__provider" src={claudeCodeIcon} alt="" draggable={false} /></PreviewSpot>
          {settings.showCollapsedText && !notch && <PreviewSpot id="text" {...spot}><span className="island-preview__task">{text.sessions.needs.title}</span></PreviewSpot>}
          {notch ? <PreviewSpot id="notch" {...spot} /> : null}
          <PreviewSpot id="right" {...spot}><span className="island-preview__ring">1</span></PreviewSpot>
        </div>
        {spot.spots ? <PreviewSpot id="leftDock" {...spot} /> : null}
        {spot.spots ? <PreviewSpot id="rightDock" {...spot} /> : null}
        {hint(COLLAPSED_SPOTS)}
        {compact ? null : <figcaption className="island-preview__caption">{text.collapsed}</figcaption>}
      </div>
      {compact ? null : <div className="island-preview__desktop">
        <div className={expandedClass} style={expandedStyle}>
          {glass && <GlassLayers rim={settings.glassRim} />}
          <AgentPagePreview />
          {spot.spots ? <PreviewSpot id="panel" {...spot} /> : null}
          {spot.spots ? <PreviewSpot id="tabs" {...spot} /> : null}
        </div>
        {hint(EXPANDED_SPOTS)}
        <figcaption className="island-preview__caption">{text.expanded}</figcaption>
      </div>}
    </figure>
  );
}

function GlassLayers({ rim }: { rim: boolean }) {
  return (
    <>
      <span className="island-preview__flow" aria-hidden="true">
        <i />
        <i />
        <i />
      </span>
      {rim && <span className="island-preview__rim" aria-hidden="true" />}
    </>
  );
}

function surfaceStyle(settings: IslandSettings, target: "collapsed" | "expanded") {
  const panelFade = buildPanelFade({
    settings,
    backgroundColor: settings.islandBackgroundColor,
    opacity: settings.opacity,
    appearanceMode: settings.appearanceMode,
    isLight: isLightIsland(settings.islandBackgroundColor),
    edge: null,
    target,
  });
  return {
    "--preview-fill": hexToRgba(settings.islandBackgroundColor, settings.opacity / 100),
    ...(panelFade ? { "--preview-panel-fade": panelFade } : {}),
    "--preview-pulse": settings.pulseColor,
    "--preview-pulse-glow": hexToRgba(settings.pulseColor, 0.72),
    "--preview-text": settings.taskTextColor,
    "--preview-ink": islandInkRgb(settings),
    ...(settings.islandOpacity < 100 ? { opacity: settings.islandOpacity / 100 } : {}),
    ...(settings.appearanceMode === "liquidGlass" ? glassVariables(settings, glassPalette({
      settings,
      accent: settings.accentMode === "pick" ? settings.accentColor : null,
      cover: null,
      background: settings.islandBackgroundColor,
    })) : {}),
  } as CSSProperties;
}
