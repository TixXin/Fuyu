import { useCallback, useEffect, useRef, useState } from "react";
import { useIslandBack } from "../../lib/island-back/useIslandBack";
import { useIslandOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import { keepValidConfirmTarget, stepConfirmTarget, type TodoConfirmTarget } from "./todoDeleteConfirm.ts";
import type { ScheduledTodo, TodoItem, TodoPageMode } from "./types";

const OPEN_OVERLAY_SELECTOR = "[role='menu'], [role='dialog'], [aria-haspopup][aria-expanded='true']";

function hitConfirmControl(event: Event): boolean {
  return event.composedPath().some((node) => node instanceof Element && node.matches("[data-confirm-control='true']"));
}

export function useTodoDeleteConfirm({
  pageMode,
  todos,
  scheduledTodos,
  onDeleteTodo,
  onDeleteScheduledTodo,
  onClearDone,
}: {
  pageMode: TodoPageMode;
  todos: readonly TodoItem[];
  scheduledTodos: readonly ScheduledTodo[];
  onDeleteTodo: (id: string) => void;
  onDeleteScheduledTodo: (id: string) => void;
  onClearDone: () => void;
}) {
  const [rawTarget, setRawTarget] = useState<TodoConfirmTarget | null>(null);
  const dismissedOnPressRef = useRef(false);
  const activeTarget = keepValidConfirmTarget(rawTarget, pageMode, todos, scheduledTodos);
  const activeRef = useRef<TodoConfirmTarget | null>(activeTarget);
  activeRef.current = activeTarget;

  useEffect(() => {
    if (rawTarget !== null && activeTarget === null) setRawTarget(null);
  }, [activeTarget, rawTarget]);

  const cancelConfirm = useCallback(() => {
    activeRef.current = null;
    setRawTarget(null);
  }, []);

  useIslandOverlayDismiss(activeTarget !== null, cancelConfirm);

  const cancelClearConfirm = useCallback(() => {
    if (activeRef.current?.kind === "clearDone") cancelConfirm();
  }, [cancelConfirm]);

  useIslandBack(
    true,
    () => {
      if (!dismissedOnPressRef.current && activeRef.current === null) return false;
      dismissedOnPressRef.current = false;
      if (activeRef.current !== null) cancelConfirm();
      return true;
    },
    2,
  );

  useEffect(() => {
    if (!activeTarget) return;
    const clearPress = () => {
      dismissedOnPressRef.current = false;
    };
    const onPointerDown = (event: PointerEvent) => {
      if (hitConfirmControl(event)) {
        clearPress();
        return;
      }
      if (event.button === 0 && activeRef.current && activeRef.current.kind !== "clearDone") {
        dismissedOnPressRef.current = true;
        window.addEventListener("click", () => queueMicrotask(clearPress), { capture: true, once: true });
        window.addEventListener("pointercancel", clearPress, { capture: true, once: true });
        window.addEventListener("blur", clearPress, { once: true });
      } else {
        clearPress();
      }
      cancelConfirm();
    };
    const onClick = (event: MouseEvent) => {
      if (!hitConfirmControl(event)) cancelConfirm();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || !activeRef.current || document.querySelector(OPEN_OVERLAY_SELECTOR)) return;
      event.preventDefault();
      event.stopPropagation();
      cancelConfirm();
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("click", onClick, true);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("click", onClick, true);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [activeTarget, cancelConfirm]);

  const step = (target: TodoConfirmTarget, onConfirm: () => void) => {
    const { next, confirmed } = stepConfirmTarget(activeRef.current, target);
    activeRef.current = next;
    setRawTarget(next);
    if (confirmed) onConfirm();
  };

  return {
    confirmTodoId: activeTarget?.kind === "todo" ? activeTarget.id : null,
    confirmScheduledId: activeTarget?.kind === "scheduled" ? activeTarget.id : null,
    confirmingClearDone: activeTarget?.kind === "clearDone",
    cancelConfirm,
    cancelClearConfirm,
    requestDeleteTodo: (id: string) => step({ kind: "todo", id }, () => onDeleteTodo(id)),
    requestDeleteScheduledTodo: (id: string) => step({ kind: "scheduled", id }, () => onDeleteScheduledTodo(id)),
    requestClearDone: () => step({ kind: "clearDone" }, onClearDone),
  };
}
