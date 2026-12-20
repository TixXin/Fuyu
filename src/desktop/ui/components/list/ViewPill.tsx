import type { KeyboardEventHandler, MouseEventHandler, PointerEventHandler, ReactNode, Ref } from "react";
import { ChevronDown } from "lucide-react";
import "./ViewPill.css";
import "./IslandListOnyx.css";

export type ViewPillContentProps = {
  icon: ReactNode;
  label: string;
  activeDot?: boolean;
};

export function ViewPillContent({ icon, label, activeDot = false }: ViewPillContentProps) {
  return (
    <>
      {icon}
      <span className="island-view-pill__label">{label}</span>
      {activeDot && <span className="island-view-pill__dot" aria-hidden="true" />}
      <ChevronDown size={12} strokeWidth={2} className="island-view-pill__caret" aria-hidden="true" />
    </>
  );
}

export type ViewPillProps = {
  icon: ReactNode;
  label: string;
  ariaLabel: string;
  tooltip?: string;
  activeDot?: boolean;
  open?: boolean;
  popupRole?: "menu" | "dialog";
  className?: string;
  triggerRef?: Ref<HTMLButtonElement>;
  onClick: MouseEventHandler<HTMLButtonElement>;
  onPointerDown?: PointerEventHandler<HTMLButtonElement>;
  onKeyDown?: KeyboardEventHandler<HTMLButtonElement>;
};

export function ViewPill({
  icon,
  label,
  ariaLabel,
  tooltip,
  activeDot = false,
  open = false,
  popupRole = "menu",
  className,
  triggerRef,
  onClick,
  onPointerDown,
  onKeyDown,
}: ViewPillProps) {
  const classes = `island-view-pill${open ? " island-view-pill--open" : ""}${className ? ` ${className}` : ""}`;
  return (
    <button
      ref={triggerRef}
      className={classes}
      type="button"
      data-window-drag="false"
      aria-label={ariaLabel}
      data-tooltip={tooltip ?? ariaLabel}
      aria-haspopup={popupRole}
      aria-expanded={open}
      onPointerDown={onPointerDown}
      onClick={onClick}
      onKeyDown={onKeyDown}
    >
      <ViewPillContent icon={icon} label={label} activeDot={activeDot} />
    </button>
  );
}
