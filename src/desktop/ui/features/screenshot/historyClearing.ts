export interface HistoryClearingDeps {
  list: () => Promise<readonly { path: string }[]>;
  remove: (path: string) => Promise<unknown>;
  ask: (asking: boolean) => void;
  fail: (failed: boolean) => void;
}

export function createHistoryClearing({ list, remove, ask, fail }: HistoryClearingDeps) {
  let request = 0;
  let deleting = Promise.resolve();
  let clears = 0;
  let askingAgain = false;
  let unsaid = false;
  const close = () => {
    ask(false);
    return ++request;
  };
  const chose = (days: number) => {
    const current = close();
    askingAgain = days === 0;
    fail(unsaid && !askingAgain);
    if (!askingAgain) {
      unsaid = false;
      return;
    }
    const answer = (asking: boolean) => {
      if (current !== request) return;
      unsaid = false;
      ask(asking);
    };
    void deleting.then(list).then((items) => answer(items.length > 0), () => answer(true));
  };
  const clear = () => {
    close();
    const current = ++clears;
    askingAgain = false;
    unsaid = false;
    fail(false);
    const report = (failed: boolean) => {
      if (current !== clears) return;
      if (askingAgain) unsaid = failed;
      else fail(failed);
    };
    deleting = deleting
      .then(list)
      .then((items) => Promise.all(items.map((item) => remove(item.path).then(() => true, () => false))))
      .then((results) => report(results.includes(false)), () => report(true));
  };
  return { chose, clear, keep: () => void close() };
}
