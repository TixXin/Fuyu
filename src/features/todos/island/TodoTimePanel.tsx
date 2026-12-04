import { useState } from "react";
import { normalizeTodoTime } from "../leadingTime";
import "./TodoTimePanel.css";

const QUICK_TIMES = ["08:00", "09:00", "10:00", "12:00", "14:00", "18:00", "20:00", "21:00"] as const;

export function TodoTimePanel({
  value,
  labels,
  onPick,
}: {
  value?: string;
  labels: { custom: string; set: string };
  onPick: (time: string) => void;
}) {
  const [draft, setDraft] = useState(value ?? "09:00");
  const picked = normalizeTodoTime(draft);

  return (
    <div className="todo-time-panel">
      <div className="todo-time-panel__quick">
        {QUICK_TIMES.map((time) => (
          <button key={time} type="button" className="todo-time-panel__chip" aria-pressed={time === value} onClick={() => onPick(time)}>
            {time}
          </button>
        ))}
      </div>
      <form
        className="todo-time-panel__custom"
        onSubmit={(event) => {
          event.preventDefault();
          if (picked) onPick(picked);
        }}
      >
        <input type="time" aria-label={labels.custom} value={draft} onChange={(event) => setDraft(event.currentTarget.value)} />
        <button type="submit" className="todo-time-panel__set" disabled={!picked}>
          {labels.set}
        </button>
      </form>
    </div>
  );
}
