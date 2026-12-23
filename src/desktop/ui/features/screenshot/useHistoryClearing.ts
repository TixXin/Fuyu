import { useEffect, useRef, useState } from "react";
import { onSectionFocus, takePendingSection } from "../../lib/settings/sectionFocus";
import { deleteHistoryScreenshot, getScreenshotHistory } from "./api";
import { createHistoryClearing } from "./historyClearing";
import { loadScreenshotSettings } from "./storage";

const SECTION = "screenshotHistory";

export function useHistoryClearing(historyDays: number) {
  const [asking, setAsking] = useState(false);
  const [failed, setFailed] = useState(false);
  const [clearing] = useState(() => createHistoryClearing({ list: getScreenshotHistory, remove: deleteHistoryScreenshot, ask: setAsking, fail: setFailed }));
  const bar = useRef<HTMLDivElement>(null);
  const jumped = useRef(false);
  const shown = asking && historyDays === 0;

  useEffect(() => {
    const askAgain = () => {
      if (!takePendingSection(SECTION)) return;
      jumped.current = true;
      if (loadScreenshotSettings().historyDays === 0) clearing.chose(0);
    };
    askAgain();
    return onSectionFocus((section) => {
      if (section === SECTION) askAgain();
    });
  }, [clearing]);

  useEffect(() => {
    if (!shown || !jumped.current) return;
    jumped.current = false;
    bar.current?.scrollIntoView?.({ block: "center" });
  }, [shown]);

  return { ...clearing, bar, asking: shown, failed };
}
