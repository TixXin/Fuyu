import { useEffect, useState } from "react";
import { useTranslation } from "../../i18n";
import { listenIslandSpaceSwitch } from "./api";
import { SPACE_SWEEP_MS, type SpaceSweep } from "./notch-ring/sweepPlan";

const NOTICE_MS = 1400;

type Options = { sweepOn: boolean; numberOn: boolean; active: boolean };

export function useSpaceSwitch({ sweepOn, numberOn, active }: Options) {
  const copy = useTranslation().island.spaceNotice;
  const [sweep, setSweep] = useState<SpaceSweep | null>(null);
  const [desktop, setDesktop] = useState<number | null>(null);

  useEffect(() => {
    if (!active || (!sweepOn && !numberOn)) return;
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listenIslandSpaceSwitch((switched) => {
      if (sweepOn) setSweep((current) => ({ key: (current?.key ?? 0) + 1, direction: switched.direction }));
      if (numberOn && switched.desktop !== null && switched.desktops > 1) setDesktop(switched.desktop);
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for desktop switches", error));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [active, sweepOn, numberOn]);

  useEffect(() => {
    if (!sweep) return;
    const timer = window.setTimeout(() => setSweep(null), SPACE_SWEEP_MS);
    return () => window.clearTimeout(timer);
  }, [sweep]);

  useEffect(() => {
    if (desktop === null) return;
    const timer = window.setTimeout(() => setDesktop(null), NOTICE_MS);
    return () => window.clearTimeout(timer);
  }, [desktop]);

  const noticeActive = active && numberOn && desktop !== null;
  return {
    sweep: active && sweepOn ? sweep : null,
    notice: { active: noticeActive, text: noticeActive ? copy(desktop) : null },
  };
}

export type SpaceNoticeController = ReturnType<typeof useSpaceSwitch>["notice"];
