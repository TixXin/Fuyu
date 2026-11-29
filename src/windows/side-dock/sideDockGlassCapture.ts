import type { SideDockEdge } from "../../lib/settings/sideDocks";
import type { GlassCaptureStart } from "../island/api";
import { createGlassCaptureHub } from "../island/glassCaptureHub";
import type { GlassCaptureSource } from "../island/useGlassCapture";
import { setSideDockGlassCaptureOptions, startSideDockGlassCapture, stopSideDockGlassCapture } from "./api";

const sources = new Map<SideDockEdge, GlassCaptureSource>();

export function sideDockGlassCapture(edge: SideDockEdge): GlassCaptureSource {
  const known = sources.get(edge);
  if (known) return known;
  const source: GlassCaptureSource = {
    hub: createGlassCaptureHub<GlassCaptureStart>(() => void stopSideDockGlassCapture(edge).catch(() => {})),
    start: (channel, blur, saturation) => startSideDockGlassCapture(edge, channel, blur, saturation),
    setOptions: (blur, saturation) => setSideDockGlassCaptureOptions(edge, blur, saturation),
  };
  sources.set(edge, source);
  return source;
}
