import { useSyncExternalStore } from "react";
import { cacheSink } from "../../core/phoneFiles.ts";
import { BUILTINS } from "../../core/surfaces.ts";
import { TransferQueue } from "../../core/transferQueue.ts";
import { surfaceCall } from "../computer/useSurfaces.ts";

export const transfers = new TransferQueue(() => (method, params) => surfaceCall(BUILTINS.files, method, params), cacheSink);

export function useTransfers() {
  return useSyncExternalStore(transfers.subscribe, transfers.snapshot, transfers.snapshot);
}
