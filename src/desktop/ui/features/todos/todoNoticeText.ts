import type { Translations } from "../../i18n/types";
import type { TodoStoreNotice } from "./todoStore";

export function todoNoticeText(notice: TodoStoreNotice, t: Pick<Translations, "localeTag" | "notebook">): string {
  const texts = t.notebook.dataNotice;
  if ("lost" in notice) {
    const images = notice.images ?? [];
    return [
      texts[notice.kind](notice.title),
      notice.lost ? texts.lostText(notice.lost) : "",
      images.length > 0 ? texts.lostImages(images.length, images.join(" ")) : "",
    ].filter(Boolean).join(" ");
  }
  const date = (value: Date, time: boolean) =>
    new Intl.DateTimeFormat(t.localeTag, { dateStyle: "medium", ...(time ? { timeStyle: "short" } : {}) }).format(value);
  const text = () => {
    if (notice.kind === "restoredBackup") {
      const at = notice.backupAt === undefined ? null : date(new Date(notice.backupAt), true);
      return notice.keptFile ? texts.restoredBackup(at) : texts.restoredMissing(at);
    }
    if (notice.kind === "restoredOld") {
      const day = notice.oldDate ? new Date(`${notice.oldDate}T00:00:00`) : null;
      return texts.restoredOld(day && !Number.isNaN(day.getTime()) ? date(day, false) : null);
    }
    return texts[notice.kind];
  };
  return notice.keptFile ? `${text()}${texts.keptFile(notice.keptFile)}` : text();
}
