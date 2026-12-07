import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { useTranslation } from "../../../i18n";

export type SideNavItem = { id: string; label: string; icon?: LucideIcon; dim?: boolean };
export type SideNavGroup = { heading: string | null; items: readonly SideNavItem[] };

export function SideNav({ label, groups, active, unread, top, onChange }: {
  label: string;
  groups: readonly SideNavGroup[];
  active: string | null;
  unread: ReadonlySet<string>;
  top?: ReactNode;
  onChange: (id: string) => void;
}) {
  const badge = useTranslation().settings.categories.whatsNew.badge;
  return (
    <nav className="isf-side" aria-label={label}>
      {top}
      {groups.map((group, index) => (
        <div key={group.heading ?? `group-${index}`} className="isf-side__group">
          {group.heading && <p className="isf-side__heading">{group.heading}</p>}
          {group.items.map((item) => {
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                className={`isf-side__item${item.id === active ? " isf-side__item--active" : ""}${item.dim ? " isf-side__item--dim" : ""}`}
                type="button"
                data-page={item.id}
                aria-current={item.id === active ? "page" : undefined}
                onClick={() => onChange(item.id)}
              >
                {Icon && <Icon size={15} strokeWidth={1.9} aria-hidden="true" />}
                <span>{item.label}</span>
                {unread.has(item.id) ? <span className="settings-tabs__new">{badge}</span> : null}
              </button>
            );
          })}
        </div>
      ))}
    </nav>
  );
}
