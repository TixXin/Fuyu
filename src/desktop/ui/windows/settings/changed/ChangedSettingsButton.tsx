import { ListRestart } from "lucide-react";
import { useTranslation } from "../../../i18n";
import "./ChangedSettingsPage.css";

export function ChangedSettingsButton({ count, onOpen }: { count: number; onOpen: () => void }) {
  const text = useTranslation().settings.changed;
  return (
    <button className="changed-settings-open" type="button" title={text.openHint} onClick={onOpen}>
      <ListRestart size={14} strokeWidth={2} aria-hidden="true" />
      <span>{text.open(count)}</span>
    </button>
  );
}
