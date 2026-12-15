import { visibilityInterval } from "../../../lib/useVisibilityInterval";
import { registerOnboardingFileShelfWatcher } from "../../plugin-kernel/onboardingRegistry";
import { getFileShelf, type FileShelfItem } from "../api";

const SHELF_POLL_MS = 800;

function newest(items: FileShelfItem[]) {
  return items.reduce((latest, item) => Math.max(latest, item.addedAt), 0);
}

registerOnboardingFileShelfWatcher((onFile) => {
  let start: number | null = null;
  let stopped = false;
  const read = () =>
    void getFileShelf()
      .then(({ items }) => {
        if (stopped) return;
        if (start === null) start = newest(items);
        else if (newest(items) > start) onFile();
      })
      .catch(() => undefined);
  read();
  const stop = visibilityInterval(read, SHELF_POLL_MS);
  return () => {
    stopped = true;
    stop();
  };
});
