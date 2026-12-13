import type { ReactNode } from "react";
import { ChevronRight, type LucideIcon } from "lucide-react";
import { useTranslation } from "../../i18n";
import { SettingsSwitch } from "./SettingsSwitch";
import "./NoticeSourceRow.css";

export type NoticeSwitch = { id: string; checked: boolean; onChange: (checked: boolean) => void };

function Cell({ column, children }: { column: string; children: ReactNode }) {
  return (
    <span className="notice-source__cell">
      <span className="notice-source__column">{column}</span>
      {children}
    </span>
  );
}

export function NoticeSourceRow({ source, icon: Icon, name, hint, island, islandSwitch, sound, phone, onOpen }: {
  source: string;
  icon: LucideIcon;
  name: string;
  hint: string;
  island: string;
  islandSwitch?: NoticeSwitch;
  sound?: NoticeSwitch;
  phone?: NoticeSwitch;
  onOpen: () => void;
}) {
  const text = useTranslation().settings.noticeCenter;
  const channel = (column: string, value: NoticeSwitch | undefined) => (
    <Cell column={column}>
      {value ? (
        <SettingsSwitch id={value.id} checked={value.checked} ariaLabel={`${name} · ${column}`} onChange={value.onChange} />
      ) : (
        <span className="notice-source__none" title={text.none} aria-label={text.none}>—</span>
      )}
    </Cell>
  );
  return (
    <div className="notice-source" data-source={source} data-search="off">
      <button className="notice-source__open" type="button" aria-label={text.open(name)} onClick={onOpen} />
      <span className="notice-source__icon" aria-hidden="true"><Icon size={17} strokeWidth={1.9} /></span>
      <span className="notice-source__text">
        <strong>{name}</strong>
        <span>{hint}</span>
      </span>
      <Cell column={text.columns.island}>
        {islandSwitch ? (
          <SettingsSwitch id={islandSwitch.id} checked={islandSwitch.checked} ariaLabel={`${name} · ${text.columns.island}`} onChange={islandSwitch.onChange} />
        ) : null}
        <span className={island ? "notice-source__value" : "notice-source__none"}>{island || text.off}</span>
      </Cell>
      {channel(text.columns.sound, sound)}
      {channel(text.columns.phone, phone)}
      <ChevronRight className="notice-source__go" size={15} strokeWidth={2} aria-hidden="true" />
    </div>
  );
}
