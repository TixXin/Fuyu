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
  shiftedAt = noteShift(shiftedAt, Date.now());
  for (const listener of listeners) listener();
}
