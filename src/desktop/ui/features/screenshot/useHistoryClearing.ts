import { useState } from "react";
import { deleteHistoryScreenshot, getScreenshotHistory } from "./api";

export function useHistoryClearing(historyDays: number) {
  const [asking, setAsking] = useState(false);
  const [failed, setFailed] = useState(false);
  const chose = (days: number) => {
    setFailed(false);
    setAsking(false);
    if (days !== 0) return;
    void getScreenshotHistory().then((items) => setAsking(items.length > 0), () => setAsking(true));
  };
  const clear = () => {
    setAsking(false);
    void getScreenshotHistory()
      .then((items) => Promise.all(items.map((item) => deleteHistoryScreenshot(item.path).then(() => true, () => false))))
      .then((results) => setFailed(results.includes(false)), () => setFailed(true));
  };
  return { asking: asking && historyDays === 0, failed: failed && historyDays === 0, chose, clear, keep: () => setAsking(false) };
}
