import { useEffect, useRef, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";

type LevelSliderProps = {
  level: number | null;
  label: string;
  title: string;
  settable: boolean;
  sendEveryMs: number;
  muted?: boolean;
  onLevel: (level: number) => void;
  onSend: (level: number, from?: number) => void;
  onDragging?: (dragging: boolean) => void;
  children: ReactNode;
};

const clamp = (level: number) => Math.min(1, Math.max(0, level));

export function LevelSlider({ level, label, title, settable, sendEveryMs, muted, onLevel, onSend, onDragging, children }: LevelSliderProps) {
  const sent = useRef(-Infinity);
  const dragged = useRef<number | null>(null);
  const pointer = useRef<number | null>(null);
  const from = useRef<number | undefined>(undefined);
  const active = settable && level !== null;
  const percent = Math.round((level ?? 0) * 100);
  const change = (next: number, force = false) => {
    const value = clamp(next);
    dragged.current = value;
    onLevel(value);
    const now = performance.now();
    if (!force && now - sent.current < sendEveryMs) return;
    sent.current = now;
    onSend(value, from.current);
  };
  const levelAt = (event: PointerEvent<HTMLElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return 1 - (event.clientY - box.top) / box.height;
  };
  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    if (!active) return;
    event.stopPropagation();
    if (pointer.current !== null && pointer.current !== event.pointerId && !event.isPrimary) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    if (pointer.current === null) from.current = level ?? undefined;
    pointer.current = event.pointerId;
    onDragging?.(true);
    change(levelAt(event), true);
  };
  const onPointerMove = (event: PointerEvent<HTMLElement>) => {
    if (pointer.current === event.pointerId) change(levelAt(event));
  };
  const finish = (event: PointerEvent<HTMLElement>, last: number | null) => {
    if (pointer.current !== event.pointerId) return;
    pointer.current = null;
    if (last !== null) change(last, true);
    from.current = undefined;
    onDragging?.(false);
  };
  const onPointerCut = (event: PointerEvent<HTMLElement>) => finish(event, dragged.current);
  useEffect(() => {
    if (settable || pointer.current === null) return;
    pointer.current = null;
    from.current = undefined;
    onDragging?.(false);
  }, [onDragging, settable]);
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (!active || level === null) return;
    const step = event.key === "ArrowUp" || event.key === "ArrowRight" ? 0.05 : event.key === "ArrowDown" || event.key === "ArrowLeft" ? -0.05 : 0;
    if (!step) return;
    event.preventDefault();
    change(level + step, true);
  };
  if (!settable) {
    return (
      <div className="levels-widget__slider" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} title={title} data-readonly="true" data-off={level === null || undefined}>
        <b style={{ height: `${percent}%` }} />
        {children}
      </div>
    );
  }
  return (
    <div
      className="levels-widget__slider"
      role="slider"
      tabIndex={active ? 0 : -1}
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      aria-disabled={!active || undefined}
      title={title}
      data-muted={muted || undefined}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={(event) => finish(event, levelAt(event))}
      onPointerCancel={onPointerCut}
      onLostPointerCapture={onPointerCut}
      onKeyDown={onKeyDown}
    >
      <b style={{ height: `${percent}%` }} />
      {children}
    </div>
  );
}
