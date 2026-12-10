import type { PointerEvent as ReactPointerEvent } from "react";
import {
  DESKTOP_RESIZE_DIRECTIONS,
  type DesktopResizeDirection,
} from "../../features/desktop-widgets/layout";

type DesktopWidgetResizeHandlesProps = {
  ariaLabel: string;
  onBeginResize: (dir: DesktopResizeDirection) => (event: ReactPointerEvent<HTMLElement>) => void;
  onMoveResize: (event: ReactPointerEvent<HTMLElement>) => void;
  onEndResize: (commit: boolean) => void;
};

export function DesktopWidgetResizeHandles({
  ariaLabel,
  onBeginResize,
  onMoveResize,
  onEndResize,
}: DesktopWidgetResizeHandlesProps) {
  return (
    <>
      {DESKTOP_RESIZE_DIRECTIONS.map((dir) => (
        <div
          key={dir}
          className={`desktop-widget-card__resize-handle desktop-widget-card__resize-handle--${dir}`}
          data-resize-dir={dir}
          role="separator"
          aria-label={ariaLabel}
          onPointerDown={onBeginResize(dir)}
          onPointerMove={onMoveResize}
          onPointerUp={() => onEndResize(true)}
          onPointerCancel={() => onEndResize(false)}
        />
      ))}
    </>
  );
}
