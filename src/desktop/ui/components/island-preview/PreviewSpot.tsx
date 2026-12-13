import type { ReactNode } from "react";
import "./PreviewSpot.css";

export type IslandSpot = "light" | "left" | "text" | "right" | "notch" | "bar" | "leftDock" | "rightDock" | "tabs" | "panel";

export interface IslandSpots {
  readonly labels: Readonly<Record<IslandSpot, string>>;
  readonly hint: string;
  readonly onPick: (spot: IslandSpot) => void;
}

export function PreviewSpot({ id, spots, onPoint, children }: {
  id: IslandSpot;
  spots: IslandSpots | undefined;
  onPoint: (spot: IslandSpot | null) => void;
  children?: ReactNode;
}) {
  if (!spots) return children;
  return (
    <button
      className={`preview-spot preview-spot--${id}`}
      type="button"
      data-spot={id}
      aria-label={spots.labels[id]}
      onClick={() => spots.onPick(id)}
      onPointerEnter={() => onPoint(id)}
      onPointerLeave={() => onPoint(null)}
      onFocus={() => onPoint(id)}
      onBlur={() => onPoint(null)}
    >
      {children}
    </button>
  );
}
