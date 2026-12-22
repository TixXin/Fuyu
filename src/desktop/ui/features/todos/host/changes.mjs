export const CHANGE_GAP_MS = 300;

export function createChangeRelay({ emit, schedule, gapMs = CHANGE_GAP_MS }) {
  let resting = false;
  let held = null;

  const pass = (change) => {
    resting = true;
    emit(change);
    schedule(() => {
      resting = false;
      if (held === null) return;
      const next = held;
      held = null;
      pass(next);
    }, gapMs);
  };

  return (message) => {
    const change = { date: typeof message?.date === "string" ? message.date : "" };
    if (resting) held = change;
    else pass(change);
  };
}
