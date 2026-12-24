function expired(signal: AbortSignal): Promise<never> {
  return new Promise((_resolve, reject) => {
    signal.onabort = () => reject(signal.reason);
  });
}

export function within<T>(ms: number, run: (signal: AbortSignal) => Promise<T>): Promise<T> {
  const signal = AbortSignal.timeout(ms);
  return Promise.race([run(signal), expired(signal)]);
}

export function pause(ms: number): Promise<void> {
  return expired(AbortSignal.timeout(ms)).catch(() => {});
}
