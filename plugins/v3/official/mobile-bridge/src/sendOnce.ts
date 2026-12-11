export const SEND_ONCE_LIMIT = 500;
export const SEND_ONCE_TTL_MS = 24 * 60 * 60 * 1000;

type Remembered = { at: number; result: Promise<unknown> };

const accepted = (value: unknown) => typeof value === "object" && value !== null && (value as { accepted?: unknown }).accepted === true;

export function createSendOnce(now: () => number = Date.now, limit = SEND_ONCE_LIMIT, ttlMs = SEND_ONCE_TTL_MS) {
  const seen = new Map<string, Remembered>();
  const forget = (key: string, entry: Remembered) => {
    if (seen.get(key) === entry) seen.delete(key);
  };
  return (deviceId: string, clientId: string | undefined, run: () => Promise<unknown>): Promise<unknown> => {
    if (!clientId) return run();
    const at = now();
    for (const [key, entry] of seen) {
      if (at - entry.at <= ttlMs) break;
      seen.delete(key);
    }
    const key = `${deviceId}\u0000${clientId}`;
    const known = seen.get(key);
    if (known) return known.result;
    const entry: Remembered = { at, result: Promise.resolve().then(run) };
    seen.set(key, entry);
    entry.result.then(
      (value) => {
        if (!accepted(value)) forget(key, entry);
      },
      () => forget(key, entry),
    );
    while (seen.size > limit) seen.delete(seen.keys().next().value as string);
    return entry.result;
  };
}
