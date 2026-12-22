import { useEffect, type Dispatch, type SetStateAction } from "react";
import { toolForKey } from "../../features/screenshot/annotations";
import { cancelScreenshot, type QuickAction, type ScreenshotAction, type ScreenshotSession } from "../../features/screenshot/api";
import type { PixelRect } from "../../features/screenshot/selection";
import type { Translations } from "../../i18n";
import type { AnnotationSelect } from "./useAnnotationSelect";
import type { Annotations } from "./useAnnotations";

type OverlayKeys = {
  annotations: Annotations;
  select: AnnotationSelect;
  chosen: PixelRect | null;
  color: string | null;
  confirmQuit: (event: KeyboardEvent) => Promise<boolean>;
  copy: () => void;
  finish: (action: ScreenshotAction) => void;
  longActive: boolean;
  quickMode: QuickAction | null;
  ready: boolean;
  session: ScreenshotSession | null;
  setSelection: (rect: PixelRect | null) => void;
  setGif: Dispatch<SetStateAction<boolean>>;
  setNotice: Dispatch<SetStateAction<string | null>>;
  t: Translations["screenshot"];
};

export function useOverlayKeys({ annotations, select, chosen, color, confirmQuit, copy, finish, longActive, quickMode, ready, session, setSelection, setGif, setNotice, t }: OverlayKeys) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (longActive || event.target instanceof HTMLTextAreaElement || annotations.editing) return;
      if (select.selected && (event.key === "Delete" || event.key === "Backspace" || event.key === "Escape")) {
        event.preventDefault();
        if (event.key === "Escape") select.clear();
        else select.remove();
        return;
      }
      const ctrl = event.ctrlKey || event.metaKey;
      const letter = event.key.toLowerCase();
      if (ctrl && letter === "z") {
        event.preventDefault();
        if (event.shiftKey) annotations.redo();
        else annotations.undo();
      } else if (ctrl && letter === "y") {
        event.preventDefault();
        annotations.redo();
      } else if (ctrl && letter === "s") {
        event.preventDefault();
        finish("save");
      } else if (ctrl && letter === "c") {
        event.preventDefault();
        copy();
      } else if (event.key === "Escape") {
        void confirmQuit(event).then((quit) => (quit ? cancelScreenshot(session?.id) : undefined)).catch((error: unknown) => console.error("Failed to cancel screenshot", error));
      } else if (event.key === "Enter") copy();
      else if (letter === "g" && !ctrl && quickMode === "record") setGif((value) => !value);
      else if (letter === "f" && !ctrl && quickMode === "record" && session && ready) setSelection({ x: 0, y: 0, width: session.width, height: session.height });
      else if (letter === "t" && !ctrl && chosen) finish("pin");
      else if (!ctrl && !event.altKey && chosen && !quickMode && toolForKey(event.key)) {
        const tool = toolForKey(event.key);
        if (tool) {
          select.clear();
          annotations.chooseTool(tool);
        }
      }
      else if (letter === "c" && !ctrl && color) {
        void navigator.clipboard
          .writeText(color)
          .then(() => setNotice(t.colorCopied(color)))
          .catch((error: unknown) => console.error("Failed to copy sampled color", error));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [annotations, select, chosen, color, confirmQuit, copy, finish, longActive, quickMode, ready, session, setSelection, setGif, setNotice, t]);
}
