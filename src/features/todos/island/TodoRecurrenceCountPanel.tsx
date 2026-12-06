import { useState } from "react";
import { MAX_RECURRENCE_REMAINING, parseRecurrenceRemaining } from "../recurrence";
import "./TodoTimePanel.css";

const QUICK_COUNTS = [2, 3, 5, 7, 10, 30] as const;

export function TodoRecurrenceCountPanel({
  value,
  labels,
  onPick,
}: {
  value?: number;
  labels: { unlimited: string; preset: (count: number) => string; custom: string; set: string };
  onPick: (remaining: number | undefined) => void;
}) {
  const [draft, setDraft] = useState(() => String(value ?? 3));
  const picked = parseRecurrenceRemaining(draft);

  return (
    <div className="todo-time-panel todo-recurrence-count-panel">
      <div className="todo-time-panel__quick">
        <button type="button" className="todo-time-panel__chip todo-time-panel__chip--wide" aria-pressed={value === undefined} onClick={() => onPick(undefined)}>
          {labels.unlimited}
        </button>
        {QUICK_COUNTS.map((count) => (
          <button key={count} type="button" className="todo-time-panel__chip" aria-pressed={count === value} onClick={() => onPick(count)}>
            {labels.preset(count)}
          </button>
        ))}
      </div>
      <form
        className="todo-time-panel__custom"
        onSubmit={(event) => {
          event.preventDefault();
          if (picked !== null) onPick(picked);
        }}
      >
        <input type="number" min={1} max={MAX_RECURRENCE_REMAINING} step={1} inputMode="numeric" aria-label={labels.custom} value={draft} onChange={(event) => setDraft(event.currentTarget.value)} />
        <button type="submit" className="todo-time-panel__set" disabled={picked === null}>
          {labels.set}
        </button>
      </form>
    </div>
  );
}
