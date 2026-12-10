import { SettingsLinkButton } from "../settings/SettingsLinkButton";
import { useTranslation } from "../../i18n";
import { restartApp } from "../../lib/crash-report/api";
import { shortcutLabel } from "../../lib/shortcut/shortcut";
import { useOtherFuyu } from "../../lib/shortcut/useOtherFuyu";
import "./ShortcutControl.css";

export function ShortcutProblemLine({ message, taken }: { message?: string | null; taken?: string | null }) {
  const text = useTranslation().settings.shortcuts;
  const other = useOtherFuyu(!message && Boolean(taken));
  if (message) return <p className="shortcut-control__error" role="alert">{message}</p>;
  if (!taken || other === undefined) return null;
  const label = shortcutLabel(taken);
  if (!other) return <p className="shortcut-control__error" role="alert">{text.takenElsewhere(label)}</p>;
  return (
    <div className="shortcut-control__problem" role="alert">
      <p className="shortcut-control__error">{text.takenByFuyu[other](label)}</p>
      <SettingsLinkButton onClick={() => void restartApp()}>{text.restartFuyu}</SettingsLinkButton>
    </div>
  );
}
