import type { Lang } from "../../i18n/format.ts";

const ISO_DATE = /^(\d{4})-(\d{2})-(\d{2})$/;

export function formatTodoDeadline(deadline: string, lang: Lang, referenceDay?: string | null): string {
  const match = ISO_DATE.exec(deadline.trim());
  if (!match) return deadline;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const refMatch = referenceDay ? ISO_DATE.exec(referenceDay) : null;
  const refYear = refMatch ? Number(refMatch[1]) : new Date().getFullYear();
  const sameYear = year === refYear;
  const date = new Date(Date.UTC(year, month - 1, day));
  try {
    const locale = lang === "zh" ? "zh-CN" : "en-US";
    const options: Intl.DateTimeFormatOptions = sameYear
      ? { month: "short", day: "numeric", timeZone: "UTC" }
      : { year: "numeric", month: "short", day: "numeric", timeZone: "UTC" };
    return new Intl.DateTimeFormat(locale, options).format(date);
  } catch {
    if (lang === "zh") return sameYear ? `${month}月${day}日` : `${year}年${month}月${day}日`;
    return sameYear ? `${month}/${day}` : `${month}/${day}/${year}`;
  }
}
