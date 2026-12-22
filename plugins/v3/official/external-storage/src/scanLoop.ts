export function createScanLoop(scanOnce: () => Promise<void>, isDisposed: () => boolean): (polled?: boolean) => Promise<void> {
  let scanning = false;
  let again = false;
  return async (polled = false) => {
    if (isDisposed()) return;
    if (scanning) {
      if (!polled) again = true;
      return;
    }
    scanning = true;
    try {
      do {
        again = false;
        await scanOnce();
      } while (again && !isDisposed());
    } finally {
      scanning = false;
    }
  };
}
