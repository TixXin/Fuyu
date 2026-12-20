import { monoNow } from "./monoClock.ts";
import { noteShift } from "./approvalGate.ts";

let shiftedAt = 0;
const listeners = new Set<() => void>();

export function subscribeShift(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function readShift(): number {
  return shiftedAt;
}

export function announceShift(): void {
  shiftedAt = noteShift(shiftedAt, monoNow());
  for (const listener of listeners) listener();
}

const contentListeners = new Set<() => void>();

export function subscribeContent(listener: () => void): () => void {
  contentListeners.add(listener);
  return () => {
    contentListeners.delete(listener);
  };
}

export function announceContent(): void {
  for (const listener of [...contentListeners]) listener();
}
