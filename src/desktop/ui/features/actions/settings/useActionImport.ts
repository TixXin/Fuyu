import { useCallback, useEffect, useMemo, useState } from "react";
import type { ActionEntry } from "@fuyu/plugin-services";
import { onActionImportRequested, takePendingActionImport, type ActionRequest } from "../api.ts";
import { importOfferOf, isActionFileName, type ImportOffer } from "./importOffer.ts";
import { actionsClient } from "./useActionList.ts";

const READ_LIMIT = 64 * 1024 + 1;

let buffered: ActionRequest | null = null;
let inFlight: Promise<void> | null = null;

const pullPending = () =>
  (inFlight ??= takePendingActionImport()
    .then((next) => {
      if (next) buffered = next;
    })
    .finally(() => {
      inFlight = null;
    }));

export type ActionImportState = {
  offer: ImportOffer | null;
  busy: boolean;
  failure: unknown;
  imported: ActionEntry | null;
  offerFiles: (files: readonly File[]) => void;
  accept: () => void;
  dismiss: () => void;
};

export function useActionImport(entries: readonly ActionEntry[] | null): ActionImportState {
  const [request, setRequest] = useState<ActionRequest | null>(null);
  const [failure, setFailure] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [imported, setImported] = useState<ActionEntry | null>(null);

  const show = useCallback((next: ActionRequest) => {
    setFailure(null);
    setImported(null);
    setRequest(next);
  }, []);

  useEffect(() => {
    let cancelled = false;
    let stop: (() => void) | null = null;
    const pull = () =>
      void pullPending()
        .then(() => {
          if (cancelled || !buffered) return;
          show(buffered);
          buffered = null;
        })
        .catch((error: unknown) => {
          if (!cancelled) setFailure(error);
        });
    pull();
    void onActionImportRequested(pull)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .catch(() => undefined);
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [show]);

  const offer = useMemo(() => (request ? importOfferOf(request, entries ?? []) : null), [request, entries]);

  const offerFiles = useCallback(
    (files: readonly File[]) => {
      const file = files.find((item) => isActionFileName(item.name)) ?? files[0];
      if (!file) return;
      void file
        .slice(0, READ_LIMIT)
        .text()
        .then((text) => show({ kind: "file", fileName: file.name, text }))
        .catch((error: unknown) => setFailure(error));
    },
    [show],
  );

  const accept = useCallback(() => {
    if (offer?.kind !== "import" || !offer.doc || busy) return;
    setBusy(true);
    setFailure(null);
    actionsClient
      .save({ doc: offer.doc, from: offer.from })
      .then((entry) => {
        setImported(entry);
        setRequest(null);
      })
      .catch((error: unknown) => setFailure(error))
      .finally(() => setBusy(false));
  }, [offer, busy]);

  const dismiss = useCallback(() => {
    setRequest(null);
    setFailure(null);
  }, []);

  return { offer, busy, failure, imported, offerFiles, accept, dismiss };
}
