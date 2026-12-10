import { AlertTriangle, RotateCcw } from "lucide-react";
import { useTranslation } from "../../i18n";
import "./SettingsLayoutGuardBanner.css";

export interface LayoutCrashNotice {
  readonly layoutId: string;
  readonly pluginId: string;
  readonly message: string;
}

export function SettingsLayoutGuardBanner({
  crash,
  escaped,
  onDisablePlugin,
  onOpenMonitor,
  onDismiss,
}: {
  crash: LayoutCrashNotice | null;
  escaped: boolean;
  onDisablePlugin?: (pluginId: string) => void;
  onOpenMonitor: () => void;
  onDismiss: () => void;
}) {
  const text = useTranslation().settings.islandFirst.layout;
  if (!crash && !escaped) return null;

  if (crash) {
    return (
      <div className="settings-layout-guard settings-layout-guard--error" role="alert">
        <AlertTriangle size={16} strokeWidth={2} className="settings-layout-guard__icon" aria-hidden="true" />
        <div className="settings-layout-guard__body">
          <strong>{text.crashedTitle(crash.pluginId)}</strong>
          <span>{crash.message || text.crashedHint}</span>
        </div>
        <div className="settings-layout-guard__actions">
          {onDisablePlugin && (
            <button type="button" className="settings-layout-guard__btn settings-layout-guard__btn--danger" onClick={() => onDisablePlugin(crash.pluginId)}>
              {text.disablePlugin}
            </button>
          )}
          <button type="button" className="settings-layout-guard__btn" onClick={onOpenMonitor}>
            {text.openMonitor}
          </button>
          <button type="button" className="settings-layout-guard__btn" onClick={onDismiss}>
            {text.dismiss}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="settings-layout-guard settings-layout-guard--info" role="status">
      <RotateCcw size={15} strokeWidth={2} className="settings-layout-guard__icon" aria-hidden="true" />
      <div className="settings-layout-guard__body">
        <strong>{text.escapedNotice}</strong>
      </div>
      <div className="settings-layout-guard__actions">
        <button type="button" className="settings-layout-guard__btn" onClick={onDismiss}>
          {text.dismiss}
        </button>
      </div>
    </div>
  );
}
