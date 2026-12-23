import { useEffect, useRef } from "react";
import { X } from "lucide-react";
import { useTranslation } from "../../i18n";
import { setPluginWindowWaiting } from "./api";
import "./PluginWindowWaiting.css";

export function PluginWindowWaiting({ onClose }: { onClose: () => void }) {
  const t = useTranslation();
  const ref = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const report = () => {
      const box = ref.current?.getBoundingClientRect();
      if (!box || box.width <= 0 || box.height <= 0) return;
      void setPluginWindowWaiting({ x: box.x, y: box.y, width: box.width, height: box.height }).catch(() => undefined);
    };
    report();
    window.addEventListener("resize", report);
    document.addEventListener("visibilitychange", report);
    return () => {
      window.removeEventListener("resize", report);
      document.removeEventListener("visibilitychange", report);
      void setPluginWindowWaiting(null).catch(() => undefined);
    };
  }, []);

  return (
    <div className="plugin-window-waiting" ref={ref} role="status">
      <span className="plugin-window-waiting__text" title={t.island.pluginWindowWaiting}>{t.island.pluginWindowWaiting}</span>
      <button type="button" className="plugin-window-waiting__close" aria-label={t.common.close} title={t.common.close} onClick={onClose}>
        <X size={14} strokeWidth={2} aria-hidden="true" />
      </button>
    </div>
  );
}
