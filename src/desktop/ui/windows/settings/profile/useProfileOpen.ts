import { useCallback, useEffect, useState } from "react";
import { onProfileOpenRequested, takePendingProfile, type PendingProfile } from "../../../lib/profile/api.ts";

let inFlight: Promise<PendingProfile | null> | null = null;

const pullPending = () =>
  (inFlight ??= takePendingProfile().finally(() => {
    inFlight = null;
  }));

export type ProfileOpenState = {
  pending: PendingProfile | null;
  failure: unknown;
  dismiss: () => void;
};

export function useProfileOpen(): ProfileOpenState {
  const [pending, setPending] = useState<PendingProfile | null>(null);
  const [failure, setFailure] = useState<unknown>(null);

  useEffect(() => {
    let cancelled = false;
    let stop: (() => void) | null = null;
    const pull = () =>
      void pullPending()
        .then((next) => {
          if (cancelled || !next) return;
          setFailure(null);
          setPending(next);
        })
        .catch((error: unknown) => {
          if (!cancelled) setFailure(error);
        });
    pull();
    void onProfileOpenRequested(pull)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .catch(() => undefined);
    return () => {
      cancelled = true;
      stop?.();
    };
  }, []);

  const dismiss = useCallback(() => {
    setPending(null);
    setFailure(null);
  }, []);

  return { pending, failure, dismiss };
}
