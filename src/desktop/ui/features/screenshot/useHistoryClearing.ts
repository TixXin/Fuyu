import { useState } from "react";
import { deleteHistoryScreenshot, getScreenshotHistory } from "./api";
import { createHistoryClearing } from "./historyClearing";

export function useHistoryClearing(historyDays: number) {
  const [asking, setAsking] = useState(false);
  const [failed, setFailed] = useState(false);
  const [clearing] = useState(() => createHistoryClearing({ list: getScreenshotHistory, remove: deleteHistoryScreenshot, ask: setAsking, fail: setFailed }));
  return { ...clearing, asking: asking && historyDays === 0, failed: failed && historyDays === 0 };
}
