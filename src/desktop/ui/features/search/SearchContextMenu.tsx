import { useEffect, useRef } from "react";
import { ArrowLeft, ArrowRight, Pin, PinOff, Play } from "lucide-react";
import { useTranslation } from "../../i18n";

export type SearchMenuAction = {
  id: "run" | "pin" | "unpin" | "move-left" | "move-right";
  label: string;
  onSelect: () => void;
};

type SearchContextMenuProps = {
  x: number;
  y: number;
  actions: readonly SearchMenuAction[];
  onClose: () => void;
};

function iconFor(id: SearchMenuAction["id"]) {
  if (id === "run") return <Play size={13} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />;
  if (id === "pin") return <Pin size={13} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />;
  if (id === "unpin") return <PinOff size={13} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />;
  if (id === "move-left") return <ArrowLeft size={13} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />;
  return <ArrowRight size={13} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />;
}

export function SearchContextMenu({ x, y, actions, onClose }: SearchContextMenuProps) {
  const t = useTranslation().search;
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onPointerDown = (event: MouseEvent) => {
      if (menuRef.current && event.target instanceof Node && !menuRef.current.contains(event.target)) {
        onClose();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [onClose]);

  if (actions.length === 0) return null;

  return (
    <div
      ref={menuRef}
      className="search-menu"
      role="menu"
      aria-label={t.menuLabel}
      style={{ left: `${x}px`, top: `${y}px` }}
      onMouseDown={(event) => event.preventDefault()}
    >
      {actions.map((action) => (
        <button
          key={action.id}
          className="search-menu__item"
          type="button"
          role="menuitem"
          onClick={() => {
            action.onSelect();
            onClose();
          }}
        >
          {iconFor(action.id)}
          <span>{action.label}</span>
        </button>
      ))}
    </div>
  );
}
