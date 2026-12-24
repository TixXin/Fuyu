import type { ReactNode } from "react";
import { useTranslation } from "../../i18n";
import "./IslandTaskbarIcon.css";

export function IslandTaskbarIcon({ mark, label, isExpanded, onOpen }: { mark: ReactNode; label: string; isExpanded: boolean; onOpen: () => void }) {
  const t = useTranslation();
  return (
    <button
      className="island__collapsed island__taskbar-icon"
      type="button"
      aria-label={t.messages.expand(label)}
      aria-hidden={isExpanded}
      aria-expanded={isExpanded}
      aria-controls="island-panel"
      inert={isExpanded}
      onClick={onOpen}
    >
      {mark}
    </button>
  );
}
