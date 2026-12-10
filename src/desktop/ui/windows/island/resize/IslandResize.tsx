import { useEffect, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "../../../i18n";
import { startIslandResize } from "../api";
import type { CollapsedEdgeResize, PanelPageSize } from "../../../lib/settings/types";
import { beginResizeDrag, endResizeDrag, getResizeState, setResizeEditing, subscribeResizeState, useResizeState, type ResizeLabel, type ResizeSpec } from "./session.ts";
import type { IslandResizeModel } from "./useIslandResize";
import { useHandleCapture, type ResizeHandle } from "./useHandleCapture";
import { useResizeEditing } from "./useResizeEditing";
import { useResizeZones } from "./useResizeZones";
import { useAltHeld } from "./useAltHeld";
import { useEdgeHold } from "./useEdgeHold";
import "./IslandResize.css";

type IslandResizeProps = {
  model: IslandResizeModel;
  expanded: boolean;
  enabled: boolean;
  barEdges?: CollapsedEdgeResize;
  barBadge?: boolean;
  size: PanelPageSize;
  extra: number;
  barWidth?: (value: number) => number;
};

const BADGE_LINGER_MS = 900;
const STUCK_MS = 400;

function spec(kind: ResizeSpec["kind"], widthSign: -1 | 0 | 1, height: boolean, preset = false): ResizeSpec {
  return { kind, widthSign, height, preset };
}

function glowClasses(drag: ResizeSpec | null, armed: string | null, expanded: boolean) {
  const out: string[] = [];
  if (drag) {
    if (drag.kind === "grab") out.push("glow-l", "glow-r");
    else if (drag.widthSign === -1) out.push("glow-l", "half-r");
    else if (drag.widthSign === 1) out.push("glow-r", "half-l");
    if (drag.height && expanded) out.push("glow-b");
  } else if (armed === "l") out.push("glow-l", "half-r");
  else if (armed === "r") out.push("glow-r", "half-l");
  else if (armed === "b") out.push("glow-b");
  return out;
}

function px(value: number) {
  return `calc(${value}px * var(--island-scale, 1))`;
}

export function IslandResize({ model, expanded, enabled, barEdges = "hover", barBadge = true, size, extra, barWidth }: IslandResizeProps) {
  const t = useTranslation();
  const text = t.island.resize;
  const rootRef = useRef<HTMLDivElement | null>(null);
  const chipsRef = useRef<HTMLDivElement | null>(null);
  const { drag, label, flash } = useResizeState();
  const altHeld = useAltHeld(enabled && !expanded && barEdges === "alt");
  const barShown = barEdges === "hover" || altHeld;
  const { armed, near } = useResizeZones(rootRef, expanded, enabled && !drag && (expanded || barShown));
  const editing = useResizeEditing(rootRef, chipsRef, model, expanded, enabled);
  const [linger, setLinger] = useState(false);
  const wasDragging = useRef(false);

  useEffect(() => {
    if (drag) {
      wasDragging.current = true;
      return;
    }
    if (!wasDragging.current) return;
    wasDragging.current = false;
    setLinger(true);
    const timer = window.setTimeout(() => setLinger(false), BADGE_LINGER_MS);
    return () => window.clearTimeout(timer);
  }, [drag]);

  const resetPanel = () => model.applyPreset("default");
  const resetBar = () => model.applyCollapsed(0);
  const start = (next: ResizeSpec) => () => {
    beginResizeDrag(next);
    const reach = next.preset && expanded
      ? { width: Math.max(...model.presets.map((preset) => preset.width)), height: Math.max(...model.presets.map((preset) => preset.height)) }
      : undefined;
    void startIslandResize(next.widthSign, next.height, reach).catch((error: unknown) => {
      console.error("Failed to start resizing the island", error);
      endResizeDrag();
    });
    let stopWatch = () => {};
    const cleanup = () => {
      window.removeEventListener("pointerup", release);
      window.removeEventListener("pointercancel", release);
      window.removeEventListener("blur", release);
      stopWatch();
    };
    function release() {
      cleanup();
      window.setTimeout(() => {
        if (getResizeState().drag === next && !document.documentElement.classList.contains("island-resizing")) endResizeDrag();
      }, STUCK_MS);
    }
    stopWatch = subscribeResizeState(() => {
      if (getResizeState().drag !== next) cleanup();
    });
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", release);
    window.addEventListener("blur", release);
  };
  useEdgeHold(rootRef, enabled && !expanded && !editing && barEdges === "hold", (widthSign) => start(spec("edge", widthSign, false, true))());
  const handles = new Map<string, ResizeHandle>();
  const handle = (name: string, next: ResizeSpec, reset?: () => void) => {
    handles.set(name, { start: start(next), reset });
    return { "data-resize-handle": name };
  };

  const labelText = (value: ResizeLabel) => {
    if (value.preset) return text.preset[value.preset];
    return [value.width, value.height].filter((id) => id !== undefined).map((id) => text.detent[id]).join(" · ");
  };
  const sizeText = expanded ? `${size.width} × ${size.height}` : barWidth ? text.notchWing(extra) : text.collapsedWidth(`${extra > 0 ? "+" : ""}${extra}`);
  const detentText = labelText(label);
  const showBadge = editing || ((drag !== null || linger) && (expanded || barBadge));
  const widthAxis = drag !== null && drag.widthSign !== 0;
  const ticks = drag && !drag.preset && widthAxis ? (expanded ? model.widths : model.collapsedSteps) : [];
  const heightTicks = drag && !drag.preset && drag.height && expanded ? model.heights : [];
  const ghosts = drag?.preset && expanded ? model.presets : [];
  const barGhosts = drag?.preset && !expanded ? model.collapsedSteps : [];
  const tickLeft = (value: number, side: -1 | 1) => (expanded
    ? `calc(50% + ${side} * ${px(value)} / 2)`
    : `calc(50% + ${side} * (100% + ${px(value - extra)}) / 2)`);

  const classes = ["island-resize", expanded ? "island-resize--panel" : "island-resize--bar", editing ? "is-editing" : "", drag ? "is-dragging" : "", ...glowClasses(drag, armed, expanded), ...near.map((name) => `is-near-${name}`)];

  const view = enabled && (
    <div ref={rootRef} className={classes.filter(Boolean).join(" ")} aria-hidden={editing ? undefined : true}>
      {expanded && (
        <>
          <span className="island-resize__glow island-resize__glow--l" />
          <span className="island-resize__glow island-resize__glow--r" />
          <span className="island-resize__glow island-resize__glow--b" />
        </>
      )}
      {!editing && expanded && (
        <>
          <span className={`island-resize__edge island-resize__edge--l${armed === "l" ? " is-armed" : ""}`} {...handle("edge-l", spec("edge", -1, false))} />
          <span className={`island-resize__edge island-resize__edge--r${armed === "r" ? " is-armed" : ""}`} {...handle("edge-r", spec("edge", 1, false))} />
          <span className={`island-resize__edge island-resize__edge--b${armed === "b" ? " is-armed" : ""}`} {...handle("edge-b", spec("edge", 0, true))} />
          <span className={`island-resize__grab${drag?.kind === "grab" ? " is-active" : ""}`} {...handle("grab", spec("grab", 1, true), resetPanel)} />
          <span className={`island-resize__knob island-resize__knob--l${drag?.kind === "knob" && drag.widthSign === -1 ? " is-active" : ""}`} {...handle("knob-l", spec("knob", -1, true, true), resetPanel)} />
          <span className={`island-resize__knob island-resize__knob--r${drag?.kind === "knob" && drag.widthSign === 1 ? " is-active" : ""}`} {...handle("knob-r", spec("knob", 1, true, true), resetPanel)} />
        </>
      )}
      {!editing && !expanded && (barShown || drag !== null) && (
        <>
          <span className={`island-resize__edge island-resize__edge--l${armed === "l" ? " is-armed" : ""}`} {...handle("bar-edge-l", spec("edge", -1, false, true))} />
          <span className={`island-resize__edge island-resize__edge--r${armed === "r" ? " is-armed" : ""}`} {...handle("bar-edge-r", spec("edge", 1, false, true))} />
          <span className={`island-resize__cap island-resize__cap--l${drag?.kind === "cap" && drag.widthSign === -1 ? " is-active" : ""}`} {...handle("cap-l", spec("cap", -1, false, true), resetBar)} />
          <span className={`island-resize__cap island-resize__cap--r${drag?.kind === "cap" && drag.widthSign === 1 ? " is-active" : ""}`} {...handle("cap-r", spec("cap", 1, false, true), resetBar)} />
        </>
      )}
      {editing && (
        <>
          <span className="island-resize__outline" />
          <span className="island-resize__bead island-resize__bead--l" {...handle("bead-l", spec("bead", -1, false, !expanded))} />
          <span className="island-resize__bead island-resize__bead--r" {...handle("bead-r", spec("bead", 1, false, !expanded))} />
          {expanded && (
            <>
              <span className="island-resize__bead island-resize__bead--b" {...handle("bead-b", spec("bead", 0, true))} />
              <span className="island-resize__bead island-resize__bead--bl" {...handle("bead-bl", spec("bead", -1, true, true))} />
              <span className="island-resize__bead island-resize__bead--br" {...handle("bead-br", spec("bead", 1, true, true))} />
            </>
          )}
          <div ref={chipsRef} className="island-resize__chips">
            {expanded
              ? model.presets.map((preset) => (
                <button key={preset.id} type="button" className={label.preset === preset.id || (preset.width === size.width && preset.height === size.height) ? "is-on" : ""} onClick={() => model.applyPreset(preset.id)}>{text.preset[preset.id]}</button>
              ))
              : model.collapsedSteps.map((step) => (
                <button key={step.id} type="button" className={step.value === extra ? "is-on" : ""} onClick={() => model.applyCollapsed(step.value)}>{text.detent[step.id]}</button>
              ))}
            <span className="island-resize__keys">{text.keys}</span>
            <button type="button" className="island-resize__done" onClick={() => setResizeEditing(false)}>{text.done}</button>
          </div>
        </>
      )}
      <div className={`island-resize__fx${drag ? " is-shown" : ""}`}>
        {ticks.flatMap((detent) => ([-1, 1] as const).map((side) => (
          <span key={`${detent.id}${side}`} className={`island-resize__tick${label.width === detent.id ? " is-on" : ""}`} style={{ left: tickLeft(detent.value, side) }} />
        )))}
        {heightTicks.map((detent) => (
          <span key={detent.id} className={`island-resize__tick island-resize__tick--y${label.height === detent.id ? " is-on" : ""}`} style={{ "--tick-y": px(detent.value) } as CSSProperties} />
        ))}
        {ghosts.map((preset) => (
          <span key={preset.id} className={`island-resize__ghost${label.preset === preset.id ? " is-on" : ""}`} style={{ width: px(preset.width), height: px(preset.height) }} />
        ))}
        {barGhosts.map((step) => (
          <span key={step.id} className={`island-resize__ghost island-resize__ghost--bar${label.width === step.id ? " is-on" : ""}`} style={{ width: barWidth ? px(barWidth(step.value)) : `calc(100% + ${px(step.value - extra)})` }} />
        ))}
      </div>
      <span className={`island-resize__badge${showBadge ? " is-shown" : ""}`}>
        <span key={flash} className="island-resize__flash" />
        <span className="island-resize__size">{sizeText}</span>
        {detentText && <span className="island-resize__detent">{detentText}</span>}
      </span>
    </div>
  );
  useHandleCapture(rootRef, handles, enabled, { expanded, syncKey: `${armed ?? ""}|${near.join(",")}|${editing ? 1 : 0}` });
  return view || null;
}
