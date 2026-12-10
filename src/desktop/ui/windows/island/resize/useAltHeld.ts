import { useEffect, useState } from "react";

export function useAltHeld(active: boolean) {
  const [held, setHeld] = useState(false);

  useEffect(() => {
    if (!active) return;
    const track = (event: PointerEvent | KeyboardEvent) => setHeld(event.altKey);
    const clear = () => setHeld(false);
    window.addEventListener("pointermove", track, true);
    window.addEventListener("pointerdown", track, true);
    window.addEventListener("keydown", track, true);
    window.addEventListener("keyup", track, true);
    window.addEventListener("blur", clear);
    return () => {
      window.removeEventListener("pointermove", track, true);
      window.removeEventListener("pointerdown", track, true);
      window.removeEventListener("keydown", track, true);
      window.removeEventListener("keyup", track, true);
      window.removeEventListener("blur", clear);
      clear();
    };
  }, [active]);

  return active && held;
}
