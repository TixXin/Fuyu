import type { MouseEventHandler, PointerEventHandler, ReactNode } from "react";
import { MessageSquareText } from "lucide-react";
import type { IslandLineContribution, IslandPreviewContribution } from "../../features/plugin-kernel/islandContributions";
import { useTranslation } from "../../i18n";
import { NotchAlertLeading, NotchAlertTrailing, type useActiveAlert } from "./NotchAlert";
import "./IslandTaskbarIcon.css";

const NO_SOURCES = {};

type IslandTaskbarIconProps = {
  light: ReactNode;
  label: string;
  isExpanded: boolean;
  preview: IslandPreviewContribution | null;
  previewIcon: ReactNode;
  notice: ReactNode;
  alert: ReturnType<typeof useActiveAlert>;
  peek: IslandLineContribution | null;
  onPointerDown: PointerEventHandler<HTMLElement>;
  onPointerEnd: () => void;
  onOpen: MouseEventHandler<HTMLElement>;
};

export function IslandTaskbarIcon({ light, label, isExpanded, preview, previewIcon, notice, alert, peek, onPointerDown, onPointerEnd, onOpen }: IslandTaskbarIconProps) {
  const t = useTranslation();
  const cell = () => {
    if (preview) return { shows: "preview", name: preview.label, view: previewIcon };
    if (notice) return { shows: "notice", name: undefined, view: <span className="island__taskbar-icon-clip">{notice}</span> };
    if (alert) return { shows: "alert", name: undefined, view: <><NotchAlertLeading alert={alert} sources={NO_SOURCES} /><span className="island__taskbar-icon-spoken"><NotchAlertTrailing alert={alert} sources={NO_SOURCES} /></span></> };
    if (peek) return { shows: "peek", name: peek.label, view: <MessageSquareText size={16} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" /> };
    return { shows: "light", name: t.messages.expand(label), view: light };
  };
  const { shows, name, view } = cell();
  const opensPanel = shows !== "preview" && shows !== "peek";
  return (
    <button
      className="island__taskbar-icon"
      type="button"
      data-shows={shows}
      data-tooltip=""
      aria-label={name}
      aria-expanded={opensPanel ? isExpanded : undefined}
      aria-controls={opensPanel ? "island-panel" : undefined}
      onPointerDown={onPointerDown}
      onPointerUp={onPointerEnd}
      onPointerCancel={onPointerEnd}
      onClick={onOpen}
    >
      {view}
    </button>
  );
}
