import { useLocale, useTranslation } from "../../../i18n";
import type { ProfilePlan } from "../../../lib/profile/plan.ts";

type ProfilePluginNotesProps = {
  plan: ProfilePlan;
  moved: ReadonlySet<string>;
  disabled: boolean;
  nameOf: (id: string) => string;
  onToggle: (id: string) => void;
};

export function ProfilePluginNotes({ plan, moved, disabled, nameOf, onToggle }: ProfilePluginNotesProps) {
  const text = useTranslation().settings.backup.profile;
  const { locale } = useLocale();
  const word = (value: string) => (value === "true" ? text.on : value === "false" ? text.off : value || text.emptyAddress);
  const weaker = new Set(plan.addresses.filter((address) => address.weaker).map((address) => address.id));
  const held = [...new Set(plan.addresses.filter((address) => address.held).map((address) => address.id))];
  return (
    <>
      {plan.addresses.length > 0 ? (
        <section className="profile-apply__group" data-profile-addresses>
          <h3 className="profile-apply__heading">{text.addresses}</h3>
          <p className="profile-apply__hint">{text.addressesHint}</p>
          <ul className="profile-apply__list">
            {plan.addresses.map((address, at) => (
              <li key={`${address.id}:${address.key}:${at}`} className="profile-apply__address" data-profile-address={address.id} data-held={address.held && !moved.has(address.id)}>
                <span className="profile-apply__name">{nameOf(address.id)} · {address.key}</span>
                <span className="profile-apply__detail">{address.weaker ? `${word(address.current ?? "")} → ${word(address.value)}` : address.current ? `${address.current} → ${address.value || text.emptyAddress}` : address.value || text.emptyAddress}</span>
              </li>
            ))}
          </ul>
          {held.map((id) => (
            <label key={id} className="profile-apply__choice">
              <input type="checkbox" checked={moved.has(id)} disabled={disabled} data-profile-move={id} onChange={() => onToggle(id)} />
              <span>{weaker.has(id) ? text.moveSecure(nameOf(id)) : text.moveAddress(nameOf(id))}</span>
            </label>
          ))}
        </section>
      ) : null}
      {plan.setAgain.length > 0 ? (
        <section className="profile-apply__group" data-profile-set-again>
          <h3 className="profile-apply__heading">{text.setAgain}</h3>
          <p className="profile-apply__hint">{text.setAgainHint}</p>
          <ul className="profile-apply__list">
            {plan.setAgain.map((item) => (
              <li key={item.id} className="profile-apply__address">
                <span className="profile-apply__name">{nameOf(item.id)}</span>
                <span className="profile-apply__detail">{item.keys.join(locale === "en" ? ", " : "、")}</span>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </>
  );
}
