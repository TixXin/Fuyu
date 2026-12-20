export interface LiveOrderStamp {
  boot: string;
  seq: number;
}

export function createLiveOrder(newBootId: () => string) {
  const boot = newBootId();
  let seq = 0;
  return {
    boot,
    next(): LiveOrderStamp {
      seq += 1;
      return { boot, seq };
    },
  };
}

export type LiveOrder = ReturnType<typeof createLiveOrder>;
