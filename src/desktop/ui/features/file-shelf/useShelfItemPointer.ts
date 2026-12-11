import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent, type PointerEvent as ReactPointerEvent } from "react";
import type { FileShelfItemProps } from "./itemProps";
import type { SelectMode } from "./selection";

const DRAG_THRESHOLD_PX = 4;
const COPIED_FLASH_MS = 1_100;

function selectMode(event: ReactMouseEvent): SelectMode {
  if (event.shiftKey) return "range";
  return event.ctrlKey || event.metaKey ? "toggle" : "single";
}

type PointerProps = Pick<FileShelfItemProps, "item" | "onSelect" | "onDragOut" | "onOpen" | "onCopy">;

export function useShelfItemPointer({ item, onSelect, onDragOut, onOpen, onCopy }: PointerProps) {
  const [copied, setCopied] = useState(false);
  const pressRef = useRef<{ x: number; y: number } | null>(null);
  const isAvailable = !item.missing && !item.unreachable;

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_FLASH_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const hitProps = {
    onPointerDown: (event: ReactPointerEvent) => {
      pressRef.current = event.button === 0 && isAvailable ? { x: event.clientX, y: event.clientY } : null;
    },
    onPointerMove: (event: ReactPointerEvent) => {
      const start = pressRef.current;
      if (!start) return;
      if ((event.buttons & 1) === 0) {
        pressRef.current = null;
        return;
      }
      if (Math.hypot(event.clientX - start.x, event.clientY - start.y) < DRAG_THRESHOLD_PX) return;
      pressRef.current = null;
      onDragOut(item.id);
    },
    onPointerUp: () => {
      pressRef.current = null;
    },
    onClick: (event: ReactMouseEvent) => onSelect(item.id, selectMode(event)),
    onDoubleClick: () => {
      if (isAvailable) onOpen(item.id);
    },
    onKeyDown: (event: ReactKeyboardEvent) => {
      if (event.key === "Enter" && isAvailable) onOpen(item.id);
    },
  };

  const copy = () => void onCopy(item.id).then((ok) => setCopied(ok));

  return { isAvailable, copied, copy, hitProps };
}
