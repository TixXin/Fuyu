export interface HistoryClearingDeps {
  list: () => Promise<readonly { path: string }[]>;
  remove: (path: string) => Promise<unknown>;
  ask: (asking: boolean) => void;
  fail: (failed: boolean) => void;
}

export function createHistoryClearing({ list, remove, ask, fail }: HistoryClearingDeps) {
  let request = 0;
  let deleting = Promise.resolve();
  const close = () => {
    ask(false);
    return ++request;
  };
  const chose = (days: number) => {
    const current = close();
    fail(false);
    if (days !== 0) return;
    const answer = (asking: boolean) => {
      if (current === request) ask(asking);
    };
    void deleting.then(list).then((items) => answer(items.length > 0), () => answer(true));
  };
  const clear = () => {
    const current = close();
    fail(false);
    const report = (failed: boolean) => {
      if (current === request) fail(failed);
    };
    deleting = deleting
      .then(list)
      .then((items) => Promise.all(items.map((item) => remove(item.path).then(() => true, () => false))))
      .then((results) => report(results.includes(false)), () => report(true));
  };
  return { chose, clear, keep: () => void close() };
}
