import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useLocale, useTranslation } from "../../../i18n";
import { NOTICE_PAUSE_CHOICES, type NoticePause, type NoticePauseChoice } from "../../../lib/notice-pause/noticePause";
import { useNoticePause } from "../../../lib/notice-pause/useNoticePause";

type Pick = "off" | NoticePauseChoice;

function usePauseText(pause: NoticePause | null) {
  const text = useTranslation().settings.noticeCenter.pause;
  const { locale } = useLocale();
  if (!pause) return undefined;
  if (pause.until === null) return text.pausedAlways;
  return text.pausedUntil(new Date(pause.until).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit", hour12: false }), pause.choice === "morning");
}

export function NoticePauseRow({ searchable }: { searchable?: boolean }) {
  const text = useTranslation().settings.noticeCenter.pause;
  const { pause, change } = useNoticePause();
  const options = [{ value: "off" as Pick, label: text.off }, ...NOTICE_PAUSE_CHOICES.map((choice) => ({ value: choice as Pick, label: text.choices[choice] }))];
  return (
    <SettingsRow
      title={text.title}
      hint={text.hint}
      description={usePauseText(pause)}
      searchable={searchable}
      className="notice-pause"
      control={<SettingsChoice value={pause?.choice ?? "off"} options={options} ariaLabel={text.title} onChange={(next) => change(next === "off" ? null : next)} />}
    />
  );
}
