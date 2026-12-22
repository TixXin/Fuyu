export function createRefreshQueue<Change>(run: (change?: Change) => Promise<void>) {
  let busy = false;
  const pending: (Change | undefined)[] = [];
  const request = async (change?: Change): Promise<void> => {
    if (busy) {
      if (change) pending.push(change);
      else if (pending.length === 0) pending.push(undefined);
      return;
    }
    busy = true;
    try {
      await run(change);
    } finally {
      busy = false;
      if (pending.length > 0) void request(pending.shift());
    }
  };
  return request;
}
