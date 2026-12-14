import { useSyncExternalStore } from "react";
import { connection } from "../../core/connection.ts";
import { cacheSink } from "../../core/phoneFiles.ts";
import { BUILTINS } from "../../core/surfaces.ts";
import { TransferHub } from "../../core/transferHub.ts";

export const transfers = new TransferHub({
  currentScope: () => connection.snapshot().focusId,
  subscribeScope: connection.subscribe,
  onForget: (listener) => connection.onForget(listener),
  callFor: (scopeId) => (method, params) => {
    const client = connection.rpcFor(scopeId);
    if (!client) return Promise.reject(Object.assign(new Error("offline"), { code: "NO_LINK" }));
    return client.request("surfaces.call", { ...BUILTINS.files, method, ...(params ? { params } : {}) }, { timeoutMs: 30_000 });
  },
  open: cacheSink,
});

export function useTransfers() {
  return useSyncExternalStore(transfers.subscribe, transfers.snapshot, transfers.snapshot);
}
