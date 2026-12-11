import { X } from "lucide-react";
import { useErrorText, useTranslation } from "../../../i18n";
import { PluginMarketDialog } from "../PluginMarketDialog";
import { ProfileApplyModal } from "./ProfileApplyModal";
import { useProfileOpen } from "./useProfileOpen";

export function ProfileApplyHost({ onOpenMarket }: { onOpenMarket: () => void }) {
  const text = useTranslation().settings.backup.profile;
  const errorText = useErrorText();
  const { pending, failure, dismiss } = useProfileOpen();
  if (pending) return <ProfileApplyModal key={`${pending.source}:${pending.label}:${pending.profile.exportedAt}`} pending={pending} onClose={dismiss} onOpenMarket={onOpenMarket} />;
  if (!failure) return null;
  return (
    <PluginMarketDialog label={text.title} size="small" onClose={dismiss} data={{ "data-profile-apply": "failed" }}>
      <div className="plugin-dialog__head">
        <div className="plugin-dialog__heading">
          <span className="plugin-dialog__title market-dialog__title">{text.title}</span>
        </div>
        <div className="plugin-dialog__head-actions">
          <button className="plugin-icon-btn" type="button" aria-label={text.close} title={text.close} onClick={dismiss}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="plugin-dialog__body">
        <p className="plugin-dialog__desc" role="alert">{errorText(failure)}</p>
      </div>
    </PluginMarketDialog>
  );
}
