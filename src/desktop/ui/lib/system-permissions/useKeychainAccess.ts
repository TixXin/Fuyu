import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "../../i18n";
import {
  approveKeychainAccess,
  getKeychainAccess,
  labelKeychainItems,
  listenKeychainProgress,
  type KeychainAccess,
  type KeychainProgress,
} from "./api";
import { labelsToFix, wantedKeychainLabels } from "./keychainLabels.ts";

export function useKeychainAccess() {
  const t = useTranslation();
  const [access, setAccess] = useState<KeychainAccess | null>(null);
  const [approving, setApproving] = useState(false);
  const [progress, setProgress] = useState<KeychainProgress | null>(null);
  const [error, setError] = useState<unknown>(null);
  const busy = useRef(false);
  const relabelTried = useRef(false);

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

  useEffect(() => {
    if (!access || busy.current || relabelTried.current) return;
    const fixes = labelsToFix(access.items, wantedKeychainLabels(t, access.items));
    if (fixes.length === 0) return;
    relabelTried.current = true;
    busy.current = true;
    void settle(labelKeychainItems(fixes)).finally(() => {
      busy.current = false;
    });
  }, [access, settle, t]);

  const approve = useCallback(() => {
    if (busy.current || !access) return;
    busy.current = true;
    setApproving(true);
    const labels = wantedKeychainLabels(t, access.items);
    void listenKeychainProgress(setProgress)
      .then((stop) => settle(approveKeychainAccess(labels)).finally(stop))
      .catch((failure: unknown) => setError(failure))
      .finally(() => {
        busy.current = false;
        setApproving(false);
        setProgress(null);
      });
  }, [access, settle, t]);

  return { access, approving, progress, error, approve };
}
