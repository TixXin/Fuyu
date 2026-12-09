type KeyWindow = Window & {
  __regressionKeys?: (payload: string) => void;
  __regressionKeysDone?: (id: number | null, error: string | null) => void;
};

const host = window as KeyWindow;
const waiting = new Map<number, { resolve: () => void; reject: (error: Error) => void }>();
let next = 0;

host.__regressionKeysDone = (id, error) => {
  const entry = id === null ? undefined : waiting.get(id);
  if (!entry || id === null) return;
  waiting.delete(id);
  if (error) entry.reject(new Error(error));
  else entry.resolve();
};

export function pressKeys(...keys: string[]): Promise<void> {
  const send = host.__regressionKeys;
  if (typeof send !== "function") return Promise.reject(new Error("真实按键只在 pnpm test:regression 里有（运行器经 CDP 按键）"));
  const id = ++next;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    send(JSON.stringify({ id, keys }));
  });
}
