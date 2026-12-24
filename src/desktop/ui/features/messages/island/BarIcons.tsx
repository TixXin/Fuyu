import { MessageSourceIcon } from "../MessageSourceIcon";
import { splitBarIcons, type BarIcon } from "./messageBarIcons.ts";
import "./BarIcons.css";

export function BarIcons({ icons, label, onOpen }: { icons: readonly BarIcon[]; label: string; onOpen: () => void }) {
  const { shown, more } = splitBarIcons(icons);
  return (
    <span role="status" aria-live="polite" aria-atomic="true">
      <button className="message-bar-icons" type="button" aria-label={label} data-tooltip="" onClick={onOpen}>
        {shown.map(({ source, account }) => <MessageSourceIcon key={source} source={source} size={16} account={account} />)}
        {more > 0 && <span className="island__more-chip">+{more}</span>}
      </button>
    </span>
  );
}
