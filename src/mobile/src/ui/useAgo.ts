import { useText } from "../i18n/useText.ts";

export function useAgo() {
  const t = useText();
  return (at: number) => {
    const ms = at > 1e12 ? at : at * 1000;
    const minutes = Math.floor((Date.now() - ms) / 60000);
    if (minutes < 1) return t("timeJustNow");
    if (minutes < 60) return t("timeMinutes", { n: minutes });
    if (minutes < 60 * 24) return t("timeHours", { n: Math.floor(minutes / 60) });
    return t("timeDays", { n: Math.floor(minutes / 1440) });
  };
}
