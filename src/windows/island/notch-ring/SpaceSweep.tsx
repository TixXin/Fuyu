import { useId } from "react";
import type { NotchRingLook } from "../../../lib/settings/notchRingSettings";
import { useReducedMotion } from "../../../lib/theme/useReducedMotion";
import { ringGeometry } from "./ringGeometry";
import { spaceSweepPlan, type SpaceSweep as SpaceSweepEvent } from "./sweepPlan";
import "./SpaceSweep.css";

type Props = {
  sweep: SpaceSweepEvent;
  look: NotchRingLook;
  accent: string;
  notch: { width: number; height: number };
};

export function SpaceSweep({ sweep, look, accent, notch }: Props) {
  const reducedMotion = useReducedMotion();
  const id = useId().replace(/:/g, "");
  const geometry = ringGeometry(notch.width, notch.height, look.gap);
  if (!geometry) return null;
  const plan = spaceSweepPlan(look, { direction: sweep.direction, accent, motion: look.motion && !reducedMotion });
  const mask = `${id}m`;
  const soft = `${id}s`;
  const flip = plan.mirror ? `translate(${geometry.width} 0) scale(-1 1)` : undefined;

  return (
    <div className="notch-space-sweep" aria-hidden="true" data-direction={sweep.direction ?? "both"}>
      <svg
        key={sweep.key}
        className="notch-space-sweep__svg"
        width={geometry.width}
        height={geometry.height}
        viewBox={`0 0 ${geometry.width} ${geometry.height}`}
        style={{ left: `calc(50% - ${geometry.width / 2}px)` }}
      >
        <defs>
          <mask id={mask} maskUnits="userSpaceOnUse" x="0" y="0" width={geometry.width} height={geometry.height}>
            <rect width={geometry.width} height={geometry.height} fill="#fff" />
            <path d={geometry.body} fill="#000" />
          </mask>
          <filter id={soft} x="-20%" y="-50%" width="140%" height="200%"><feGaussianBlur stdDeviation={1.5 + look.width} /></filter>
        </defs>
        <g mask={`url(#${mask})`} transform={flip}>
          {plan.layers.map((layer, index) => (
            <g key={index} opacity={layer.opacity}>
              <path
                className={`notch-space-sweep__line notch-space-sweep__line--${layer.animation}`}
                d={geometry[layer.path]}
                fill="none"
                style={{ stroke: layer.paint === "white" ? "#ffffff" : plan.color }}
                strokeWidth={layer.width}
                strokeLinecap="round"
                pathLength={layer.animation === "flash" ? undefined : 1000}
                strokeDasharray={layer.animation === "comet" ? "180 2000" : layer.animation === "fall" ? "220 2000" : undefined}
                filter={layer.blur ? `url(#${soft})` : undefined}
              />
            </g>
          ))}
        </g>
      </svg>
    </div>
  );
}
