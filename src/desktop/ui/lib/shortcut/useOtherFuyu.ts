import { useEffect, useState } from "react";
import { getOtherFuyu, type OtherFuyu } from "./api";

export function useOtherFuyu(active: boolean): OtherFuyu | null | undefined {
  const [other, setOther] = useState<OtherFuyu | null | undefined>(undefined);
  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    void getOtherFuyu().then((value) => value ?? null, () => null).then((answer) => { if (!cancelled) setOther(answer); });
    return () => { cancelled = true; };
  }, [active]);
  return active ? other : undefined;
}
