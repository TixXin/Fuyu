import { useEffect, useState } from "react";
import { setBoundedMap, touchBoundedMap } from "../../lib/boundedCache";
import { getClipboardLinkPreview, type ClipboardLinkPreview } from "./api";

const LINK_PREVIEW_LIMIT = 128;
const linkPreviews = new Map<string, Promise<ClipboardLinkPreview | null>>();

export function useLinkPreview(url: string | null, enabled: boolean) {
  const [preview, setPreview] = useState<ClipboardLinkPreview | null>(null);
  useEffect(() => {
    setPreview(null);
    if (!url || !enabled) return;
    let request = touchBoundedMap(linkPreviews, url);
    if (!request) {
      request = getClipboardLinkPreview(url).catch(() => null);
      setBoundedMap(linkPreviews, url, request, LINK_PREVIEW_LIMIT);
    }
    let cancelled = false;
    void request.then((next) => { if (!cancelled) setPreview(next); });
    return () => { cancelled = true; };
  }, [url, enabled]);
  return preview;
}
