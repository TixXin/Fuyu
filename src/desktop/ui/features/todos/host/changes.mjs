export const CHANGE_GAP_MS = 300;
export const NOTE_SETTLE_MS = 1500;

export function createChangeRelay({ emit, schedule, gapMs = CHANGE_GAP_MS, settleMs = NOTE_SETTLE_MS }) {
  let resting = false;
  let held = null;
  let stopSettling = null;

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
  const tell = (change) => {
    if (resting) held = change;
    else pass(change);
  };

  return (message) => {
    const change = { date: typeof message?.date === "string" ? message.date : "" };
    stopSettling?.();
    stopSettling = null;
    if (message?.noteOnly !== true) return tell(change);
    stopSettling = schedule(() => {
      stopSettling = null;
      tell(change);
    }, settleMs);
  };
}
