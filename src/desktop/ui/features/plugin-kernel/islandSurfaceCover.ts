const RASTER_DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|jpg|gif|webp|avif);base64,[A-Za-z0-9+/=]+$/i;
const ENCODED_TRAVERSAL_RE = /%(?:2e|2f|5c|00|25)/i;

export function isSafeSurfaceCoverUrl(cover: string | undefined | null, plugin: string): string | undefined {
  if (typeof cover !== "string") return undefined;
  const trimmed = cover.trim();
  if (!trimmed || /[\r\n\0]/.test(trimmed)) return undefined;
  if (RASTER_DATA_IMAGE_RE.test(trimmed)) return trimmed;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return undefined;
  }
  if (parsed.username || parsed.password) return undefined;
  if (parsed.protocol === "https:") return trimmed;
  const isPluginHost =
    (parsed.protocol === "fuyu-plugin:" && parsed.hostname === "localhost") ||
    (parsed.protocol === "http:" && parsed.hostname === "fuyu-plugin.localhost");
  if (isPluginHost) {
    const rawPath = parsed.pathname;
    if (ENCODED_TRAVERSAL_RE.test(rawPath)) return undefined;
    let decoded: string;
    try {
      decoded = decodeURIComponent(rawPath);
    } catch {
      return undefined;
    }
    for (const path of [rawPath, decoded]) {
      if (path.includes("\\") || path.includes("\0")) return undefined;
      if (path.split("/").some((part) => part === ".." || part === ".")) return undefined;
    }
    const prefix = `/packages/${plugin}/`;
    if (rawPath.startsWith(prefix) && decoded.startsWith(prefix) && decoded.length > prefix.length) return trimmed;
  }
  return undefined;
}
