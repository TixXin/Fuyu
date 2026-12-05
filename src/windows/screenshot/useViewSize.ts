import { useEffect, useState } from "react";
import type { Size } from "../../features/screenshot/selection";

export function useViewSize(): Size {
  const [view, setView] = useState<Size>({ width: window.innerWidth, height: window.innerHeight });
  useEffect(() => {
    const update = () => setView({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);
  return view;
}
