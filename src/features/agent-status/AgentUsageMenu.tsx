import { Check, ChevronDown, SlidersHorizontal } from "lucide-react";
import { RowMenu, type RowMenuItem } from "../../components/list/RowMenu";
import "../../components/list/ViewPill.css";
import { useTranslation } from "../../i18n";
import { AGENT_USAGE_COLUMNS, AGENT_USAGE_LAYOUTS, AGENT_USAGE_STYLES, type AgentUsageItem, type AgentUsageLayout, type AgentUsageReset, type AgentUsageSource, type AgentUsageStyle } from "./agentSettings";
import { LAYOUT_CONTROLS, USAGE_SOURCE_LABELS, type UsageView } from "./usage";

export type UsageViewChange = (patch: { agentUsageHidden?: AgentUsageItem[]; agentUsageTightest?: boolean; agentUsageReset?: AgentUsageReset; agentUsageLayout?: AgentUsageLayout; agentUsageStyle?: AgentUsageStyle }) => void;

function mark(on: boolean) {
  return <Check size={14} strokeWidth={2.4} style={{ opacity: on ? 1 : 0 }} aria-hidden="true" />;
}

export function AgentUsageMenu({ view, sources, onChange }: { view: UsageView; sources: readonly AgentUsageSource[]; onChange: UsageViewChange }) {
  const t = useTranslation();
  const text = t.agent.usage;
  const shown = (item: AgentUsageItem) => !view.hidden.includes(item);
  const toggle = (item: AgentUsageItem, group: readonly AgentUsageItem[]): RowMenuItem => {
    const on = shown(item);
    const last = on && group.filter(shown).length === 1;
    const label = item === "models" ? text.models : item === "fiveHour" || item === "sevenDay" ? text[item] : USAGE_SOURCE_LABELS[item];
    return {
      key: item,
      label,
      icon: mark(on),
      keepOpen: true,
      disabled: last,
      onSelect: () => onChange({ agentUsageHidden: on ? [...view.hidden, item] : view.hidden.filter((hidden) => hidden !== item) }),
    };
  };
  const layout = view.layout ?? "chips";
  const controls = LAYOUT_CONTROLS[layout];
  const items: RowMenuItem[] = [
    ...AGENT_USAGE_LAYOUTS.map((value): RowMenuItem => ({ key: `layout-${value}`, label: text.layouts[value], icon: mark(layout === value), keepOpen: true, onSelect: () => onChange({ agentUsageLayout: value }) })),
    ...(controls.style ? AGENT_USAGE_STYLES.map((value): RowMenuItem => ({ key: `style-${value}`, label: text.styles[value], icon: mark(view.style === value), keepOpen: true, onSelect: () => onChange({ agentUsageStyle: value }) })) : []),
    ...(sources.length > 1 || sources.some((item) => !shown(item)) ? sources.map((item) => toggle(item, sources)) : []),
    ...AGENT_USAGE_COLUMNS.map((item) => toggle(item, AGENT_USAGE_COLUMNS)),
    ...(controls.tightest ? [{ key: "tightest", label: text.tightest, icon: mark(view.tightest), keepOpen: true, onSelect: () => onChange({ agentUsageTightest: !view.tightest }) }] : []),
    ...(controls.reset ? [{ key: "reset", label: text.reset, icon: mark(view.reset !== "off"), keepOpen: true, onSelect: () => onChange({ agentUsageReset: view.reset === "off" ? "tightest" : "off" }) }] : []),
  ];

  return (
    <span className="agent-usage__menu">
      <RowMenu label={text.menu} items={items} buttonClassName="island-view-pill agent-usage__menu-button">
        <SlidersHorizontal size={12} strokeWidth={2} aria-hidden="true" />
        <span className="island-view-pill__label">{text.layouts[layout]}</span>
        <ChevronDown size={12} strokeWidth={2} className="island-view-pill__caret" aria-hidden="true" />
      </RowMenu>
    </span>
  );
}
