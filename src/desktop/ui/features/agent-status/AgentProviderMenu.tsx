import { Ellipsis } from "lucide-react";
import { RowMenu, type RowMenuItem } from "../../components/list/RowMenu";
import "./AgentProviderMenu.css";

export type AgentProviderMenuItem = { key: string; label: string; disabled?: boolean; onSelect: () => void };

export function AgentProviderMenu({ label, items, hint }: { label: string; items: AgentProviderMenuItem[]; hint?: string }) {
  const menuItems: RowMenuItem[] = items.map((item) => ({
    key: item.key,
    label: item.label,
    disabled: item.disabled,
    dataMenuItem: item.key,
    onSelect: item.onSelect,
  }));

  return (
    <div className="agent-provider-menu">
      <RowMenu
        label={label}
        items={menuItems}
        buttonClassName="agent-provider-menu__button"
        footer={hint ? <div className="agent-provider-menu__hint">{hint}</div> : null}
      >
        <Ellipsis size={16} strokeWidth={2.2} aria-hidden="true" />
      </RowMenu>
    </div>
  );
}
