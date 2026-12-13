import { useEffect, useRef } from "react";
import type { MessageView } from "../Messages";
import type { MessageSource } from "../messagePreview";
import { resolveMessageSource } from "./messageSource";

export function useSourceFallback(source: MessageView, enabled: Partial<Readonly<Record<MessageSource, boolean>>>, setSource: (source: MessageView) => void) {
  const signature = JSON.stringify(enabled);
  const enabledRef = useRef(enabled);
  enabledRef.current = enabled;
  useEffect(() => {
    const next = resolveMessageSource(source, enabledRef.current);
    if (next !== source) setSource(next);
  }, [source, signature, setSource]);
}
