import { Power } from "lucide-react";
import { useTranslation } from "../../i18n";
import { useQuitConfirm } from "../../lib/quit-guard/useQuitConfirm";
import "./QuitGuardToast.css";

export function QuitGuardToast({ visible }: { visible?: boolean }) {
  const hint = useTranslation().common.quitConfirmHint;
  const listened = useQuitConfirm(visible === undefined);
  const shown = visible ?? listened;
  if (!shown) return null;
  return (
    <div className="quit-guard-toast" role="status" aria-live="polite">
      <span className="quit-guard-toast__pill">
        <Power className="quit-guard-toast__icon" size={13} strokeWidth={2.2} aria-hidden="true" />
        <span className="quit-guard-toast__text">{hint}</span>
      </span>
    </div>
  );
}
