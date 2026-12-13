import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { isMacOS } from "../../lib/platform";
import type { SideDockEdge } from "../../lib/settings/sideDocks";
import type { IslandSettings } from "../../lib/settings/types";
import { drawnCornerShape } from "../island/islandOutline";
import type { NativeGlassState } from "../island/types";
import { syncSideDockGlass, type SideDockGlassFrame } from "./api";
import { sideDockGlassCapture } from "./sideDockGlassCapture";
import type { SideDockSurface } from "./sideDockSurfaceStyle";

type Look = Omit<SideDockGlassFrame, "left" | "top" | "width" | "height" | "radius">;

function rgbOf(hex: string): [number, number, number] {
  const value = /^#?([0-9a-f]{6})$/i.exec(hex.trim())?.[1] ?? "000000";
  return [0, 2, 4].map((at) => parseInt(value.slice(at, at + 2), 16)) as [number, number, number];
}

function readFrame(drawer: HTMLElement, look: Look): SideDockGlassFrame | null {
  const style = window.getComputedStyle(drawer);
  if ((parseFloat(style.opacity) || 0) < 0.5) return null;
  const rect = drawer.getBoundingClientRect();
  if (rect.width < 1 || rect.height < 1) return null;
  const radius = Math.max(
    parseFloat(style.borderTopLeftRadius) || 0,
    parseFloat(style.borderTopRightRadius) || 0,
    parseFloat(style.borderBottomLeftRadius) || 0,
    parseFloat(style.borderBottomRightRadius) || 0,
  );
  return { left: rect.left, top: rect.top, width: rect.width, height: rect.height, radius, ...look };
}

export function useSideDockGlass({
  edge,
  surface,
  settings,
  stages,
  open,
}: {
  edge: SideDockEdge;
  surface: SideDockSurface;
  settings: IslandSettings;
  stages: number;
  open: boolean;
}) {
  const drawerRef = useRef<HTMLElement>(null);
  const [reported, setReported] = useState<NativeGlassState>("css-fallback");
  const wanted = isMacOS && isTauri() && surface.isGlass && settings.glassBackdrop === "native" && open;
  const squircle = drawnCornerShape(settings.islandCornerShape) === "squircle";
  const look = useMemo<Look>(
    () => ({
      attached: stages === 2 ? edge : null,
      squircle,
      light: surface.isLight,
      tint: rgbOf(surface.backgroundHex),
      intensity: surface.intensity,
    }),
    [edge, squircle, stages, surface.backgroundHex, surface.intensity, surface.isLight],
  );
  const lookRef = useRef(look);
  const resend = useRef(() => {});

  useEffect(() => {
    lookRef.current = look;
    resend.current();
  }, [look]);

  useEffect(() => {
    const drawer = drawerRef.current;
    if (!wanted || !drawer) return;
    let alive = true;
    let raf = 0;
    let last = "";
    const send = (frame: SideDockGlassFrame | null) => {
      const key = JSON.stringify(frame);
      if (key === last) return;
      last = key;
      void syncSideDockGlass(edge, frame).then(
        (state) => alive && setReported(state),
        () => alive && setReported("css-fallback"),
      );
    };
    const tick = () => {
      send(readFrame(drawer, lookRef.current));
      raf = drawer.getAnimations().length > 0 ? requestAnimationFrame(tick) : 0;
    };
    const kick = () => {
      if (!raf) raf = requestAnimationFrame(tick);
    };
    resend.current = kick;
    const observer = new ResizeObserver(kick);
    observer.observe(drawer);
    window.addEventListener("resize", kick);
    drawer.addEventListener("transitionrun", kick);
    drawer.addEventListener("transitionend", kick);
    kick();
    return () => {
      alive = false;
      resend.current = () => {};
      if (raf) cancelAnimationFrame(raf);
      observer.disconnect();
      window.removeEventListener("resize", kick);
      drawer.removeEventListener("transitionrun", kick);
      drawer.removeEventListener("transitionend", kick);
      void syncSideDockGlass(edge, null).catch(() => {});
      setReported("css-fallback");
    };
  }, [edge, wanted]);

  const nativeState: NativeGlassState = wanted && reported === "active" ? "active" : "css-fallback";
  const captureSource = useMemo(() => sideDockGlassCapture(edge), [edge]);
  return { drawerRef, nativeState, captureSource };
}
