import { useCallback, useEffect, useRef, useState } from "react";
import { approveKeychainAccess, getKeychainAccess, type KeychainAccess } from "./api";

export function useKeychainAccess() {
  const [access, setAccess] = useState<KeychainAccess | null>(null);
  const [approving, setApproving] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const busy = useRef(false);

  const settle = useCallback((request: Promise<KeychainAccess | null>) => request
    .then((next) => {
      setAccess(next ?? null);
      setError(null);
    })
    .catch((failure: unknown) => setError(failure)), []);

  const refresh = useCallback(() => {
    if (!busy.current) void settle(getKeychainAccess());
  }, [settle]);

  useEffect(() => {
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [refresh]);

  const approve = useCallback(() => {
    if (busy.current) return;
    busy.current = true;
    setApproving(true);
    void settle(approveKeychainAccess()).finally(() => {
      busy.current = false;
      setApproving(false);
    });
  }, [settle]);

  return { access, approving, error, approve };
}
