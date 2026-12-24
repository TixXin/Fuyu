export function followNative<T>(
  listen: (handler: (value: T) => void) => Promise<() => void>,
  read: () => Promise<T>,
  apply: (value: T) => void,
  failed: (error: unknown) => void,
): () => void {
  let stopped = false;
  let heard = false;
  let unlisten: (() => void) | null = null;

  void listen((value) => {
    heard = true;
    if (!stopped) apply(value);
  })
    .then((stopListening) => {
      if (stopped) {
        stopListening();
        return;
      }
      unlisten = stopListening;
      return read().then((value) => {
        if (!stopped && !heard) apply(value);
      });
    })
    .catch(failed);

  return () => {
    stopped = true;
    unlisten?.();
  };
}
