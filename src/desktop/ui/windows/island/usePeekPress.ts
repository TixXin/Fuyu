import { useEffect, useLayoutEffect, useRef } from "react";

const HANDLES_ITSELF = ".island__collapsed, button, a, input, textarea, select, [role='button']";

const landsOnControl = (event: Event) => event.target instanceof Element && event.target.closest(HANDLES_ITSELF) !== null;

export function usePeekPress(comingOut: boolean, onOpen: () => void) {
  const latest = useRef({ comingOut, onOpen });
  useLayoutEffect(() => {
    latest.current = { comingOut, onOpen };
  });

  useEffect(() => {
    let pressed = false;
    const press = (event: PointerEvent) => {
      pressed = event.button === 0 && latest.current.comingOut && !landsOnControl(event);
    };
    const click = (event: MouseEvent) => {
      const opens = pressed && !landsOnControl(event);
      pressed = false;
      if (opens) latest.current.onOpen();
    };
    window.addEventListener("pointerdown", press, true);
    window.addEventListener("click", click);
    return () => {
      window.removeEventListener("pointerdown", press, true);
      window.removeEventListener("click", click);
    };
  }, []);
}
