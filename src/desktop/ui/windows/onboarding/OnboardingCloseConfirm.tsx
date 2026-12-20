import { AlertTriangle } from "lucide-react";
import { useTranslation } from "../../i18n";
import "./OnboardingCloseConfirm.css";

export function OnboardingCloseConfirm({
  pendingCount,
  onStay,
  onConfirmCancel,
}: {
  pendingCount: number;
  onStay: () => void;
  onConfirmCancel: () => void;
}) {
  const text = useTranslation().onboarding.runtime;
  return (
    <div className="onboarding-confirm" role="alertdialog" aria-modal="true" aria-labelledby="onboarding-confirm-title" data-onboarding-close-confirm>
      <div className="onboarding-confirm__box">
        <div className="onboarding-confirm__head">
          <AlertTriangle size={16} className="onboarding-confirm__icon" aria-hidden="true" />
          <h2 id="onboarding-confirm-title" className="onboarding-confirm__title">
            {text.closeConfirmTitle}
          </h2>
        </div>
        <p className="onboarding-confirm__body">{text.closeConfirmBody(pendingCount)}</p>
        <div className="onboarding-confirm__actions">
          <button
            type="button"
            className="onboarding__button onboarding__button--primary"
            data-action="onboarding-confirm-stay"
            onClick={onStay}
          >
            {text.closeConfirmStay}
          </button>
          <button
            type="button"
            className="onboarding__button onboarding-confirm__danger"
            data-action="onboarding-confirm-cancel-close"
            onClick={onConfirmCancel}
          >
            {text.closeConfirmCancel}
          </button>
        </div>
      </div>
    </div>
  );
}
