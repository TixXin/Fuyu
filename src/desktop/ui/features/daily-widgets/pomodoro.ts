import { useSyncExternalStore } from "react";
import { dismissPomodoroReminder, forgetFinishedPomodoros, getFinishedPomodoros, listenPomodoroFinished, reportPomodoro } from "./api.ts";
import { POMODORO_LENGTHS } from "./dailyFormat.ts";
import { withFinishedRound, type PomodoroRound } from "./pomodoroRound.ts";
import { commitDaily, currentDaily } from "./store.ts";

const ANNOUNCE_WITHIN_MS = 10 * 60_000;

export type FinishedPomodoro = { minutes: number; at: number };

let finished: FinishedPomodoro | null = null;
let announcedAt = 0;
let connectionCount = 0;
let disconnectActive: (() => void) | null = null;
const finishedListeners = new Set<() => void>();

function setFinished(next: FinishedPomodoro | null) {
  if (finished === next) return;
  finished = next;
  for (const listener of finishedListeners) listener();
}

export function useFinishedPomodoro(): FinishedPomodoro | null {
  return useSyncExternalStore(
    (listener) => {
      finishedListeners.add(listener);
      return () => {
        finishedListeners.delete(listener);
      };
    },
    () => finished,
  );
}

const logFailure = (error: unknown) => console.error("Failed to reach the pomodoro clock", error);

function announce({ endsAt, minutes }: PomodoroRound) {
  if (endsAt <= announcedAt) return;
  announcedAt = endsAt;
  setFinished({ minutes, at: endsAt });
}

export function dismissFinishedPomodoro() {
  if (finished) void dismissPomodoroReminder(finished.at).catch(logFailure);
  setFinished(null);
}

async function recordFinished() {
  const rounds = (await getFinishedPomodoros()) ?? [];
  if (rounds.length === 0) return;
  for (const round of rounds) {
    const state = currentDaily();
    const next = withFinishedRound(state, round);
    if (next !== state) commitDaily(next);
    if (Date.now() - round.endsAt <= ANNOUNCE_WITHIN_MS) announce(round);
  }
  await forgetFinishedPomodoros(rounds.map((round) => round.endsAt));
}

export function connectPomodoro() {
  connectionCount += 1;
  if (connectionCount === 1) {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listenPomodoroFinished((round) => {
      if (cancelled) return;
      if (round.announce) announce(round);
      void recordFinished().catch(logFailure);
    })
      .then((stop) => {
        if (cancelled) {
          stop();
          return;
        }
        unlisten = stop;
        return recordFinished().then(() => {
          if (cancelled) return;
          const { endsAt, minutes } = currentDaily().pomodoro;
          return endsAt === null ? undefined : reportPomodoro({ endsAt, minutes });
        });
      })
      .catch(logFailure);
    disconnectActive = () => {
      cancelled = true;
      unlisten?.();
      unlisten = null;
      setFinished(null);
    };
  }
  let released = false;
  return () => {
    if (released) return;
    released = true;
    connectionCount = Math.max(0, connectionCount - 1);
    if (connectionCount === 0) {
      disconnectActive?.();
      disconnectActive = null;
    }
  };
}

export function pomodoroLeft(now: number): number {
  const { endsAt, leftMs } = currentDaily().pomodoro;
  return endsAt === null ? leftMs : Math.max(0, endsAt - now);
}

export function startPomodoro(now: number) {
  const state = currentDaily();
  if (state.pomodoro.endsAt !== null) return;
  setFinished(null);
  const endsAt = now + state.pomodoro.leftMs;
  commitDaily({ ...state, pomodoro: { ...state.pomodoro, endsAt } });
  void reportPomodoro({ endsAt, minutes: state.pomodoro.minutes }).catch(logFailure);
}

export function pausePomodoro(now: number) {
  const state = currentDaily();
  if (state.pomodoro.endsAt === null) return;
  commitDaily({ ...state, pomodoro: { ...state.pomodoro, endsAt: null, leftMs: Math.max(1000, state.pomodoro.endsAt - now) } });
  void reportPomodoro(null).catch(logFailure);
}

export function resetPomodoro() {
  const state = currentDaily();
  const { endsAt, minutes } = state.pomodoro;
  commitDaily({ ...state, pomodoro: { endsAt: null, leftMs: minutes * 60_000, minutes } });
  if (endsAt !== null) void reportPomodoro(null).catch(logFailure);
}

export function cyclePomodoroLength() {
  const state = currentDaily();
  if (state.pomodoro.endsAt !== null) return;
  const at = POMODORO_LENGTHS.findIndex((length) => length === state.pomodoro.minutes);
  const minutes = POMODORO_LENGTHS[(at + 1) % POMODORO_LENGTHS.length] ?? POMODORO_LENGTHS[0];
  commitDaily({ ...state, pomodoro: { endsAt: null, leftMs: minutes * 60_000, minutes } });
}

export function settlePomodoro(now: number) {
  const state = currentDaily();
  const { endsAt, minutes } = state.pomodoro;
  if (endsAt !== null && endsAt <= now) commitDaily(withFinishedRound(state, { endsAt, minutes }));
}
