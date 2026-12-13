import { useEffect } from "react";
import { listenIslandFileDrop, setIslandFileDropAccepted } from "./drop/api";
import { hasDroppableHtmlPayload, islandDropGateway } from "./islandDropGateway";

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.isContentEditable ||
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target.closest("[contenteditable='true'], input, textarea") !== null
  );
}

export function useIslandDropGateway(): void {
  useEffect(() => {
    const offAcceptance = islandDropGateway.onAcceptanceChange((accepted) => {
      void setIslandFileDropAccepted(accepted).catch((error) => {
        console.error("Failed to sync island file drop state", error);
      });
    });

    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listenIslandFileDrop((event) => {
      islandDropGateway.handleNativeEvent(event);
    })
      .then((nextUnlisten) => {
        if (cancelled) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch((error) => {
        console.error("Failed to listen for dropped files", error);
      });

    let internalDrag = false;
    const onDragStart = () => {
      internalDrag = true;
    };
    const onDragEnd = () => {
      internalDrag = false;
    };
    const onDragOver = (event: DragEvent) => {
      if (internalDrag || event.defaultPrevented || isEditableTarget(event.target)) return;
      if (!hasDroppableHtmlPayload(event.dataTransfer)) return;
      event.preventDefault();
      if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
    };
    const onDrop = (event: DragEvent) => {
      const wasInternal = internalDrag;
      internalDrag = false;
      if (wasInternal || event.defaultPrevented || isEditableTarget(event.target)) return;
      const payload = islandDropGateway.handleHtmlDrop(event.dataTransfer, false);
      if (payload) event.preventDefault();
    };

    window.addEventListener("dragstart", onDragStart, true);
    window.addEventListener("dragend", onDragEnd, true);
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("drop", onDrop);

    return () => {
      cancelled = true;
      offAcceptance();
      unlisten?.();
      window.removeEventListener("dragstart", onDragStart, true);
      window.removeEventListener("dragend", onDragEnd, true);
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("drop", onDrop);
      void setIslandFileDropAccepted(false).catch(() => undefined);
    };
  }, []);
}
