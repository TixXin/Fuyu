import { LayoutGrid, SlidersHorizontal } from "lucide-react";
import { RowMenu, type RowMenuGroup, type RowMenuItem } from "../../components/list/RowMenu";
import { ViewPillContent } from "../../components/list/ViewPill";
import { useTranslation } from "../../i18n";
import { AGENT_USAGE_COLUMNS, AGENT_USAGE_LAYOUTS, AGENT_USAGE_RING_STYLES, AGENT_USAGE_SHOWS, AGENT_USAGE_STYLES, type AgentUsageItem, type AgentUsageLayout, type AgentUsageReset, type AgentUsageRingStyle, type AgentUsageShow, type AgentUsageSource, type AgentUsageStyle } from "./agentSettings";
import { LAYOUT_CONTROLS, USAGE_SOURCE_LABELS, type UsageView } from "./usage";

export type UsageViewChange = (patch: { agentUsageHidden?: AgentUsageItem[]; agentUsageTightest?: boolean; agentUsageReset?: AgentUsageReset; agentUsageLayout?: AgentUsageLayout; agentUsageStyle?: AgentUsageStyle; agentUsageShow?: AgentUsageShow; agentUsageRingStyle?: AgentUsageRingStyle }) => void;

export function AgentUsageMenu({ view, sources, onChange, onOpenOverview }: { view: UsageView; sources: readonly AgentUsageSource[]; onChange: UsageViewChange; onOpenOverview?: () => void }) {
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
      selected: on,
      disabled: last,
      onSelect: () => onChange({ agentUsageHidden: on ? [...view.hidden, item] : view.hidden.filter((hidden) => hidden !== item) }),
    };
  };
  const layout = view.layout ?? "chips";
  const controls = LAYOUT_CONTROLS[layout];
  const groups: RowMenuGroup[] = [
    {
      key: "layout",
      label: text.groups.layout,
      selection: "radio",
      keepOpen: true,
      items: AGENT_USAGE_LAYOUTS.map((value): RowMenuItem => ({
        key: `layout-${value}`,
        label: text.layouts[value],
        selected: layout === value,
        onSelect: () => onChange({ agentUsageLayout: value }),
      })),
    },
    ...(controls.style ? [{
      key: "style",
      label: text.groups.style,
      selection: "radio" as const,
      keepOpen: true,
      items: AGENT_USAGE_STYLES.map((value): RowMenuItem => ({
        key: `style-${value}`,
        label: text.styles[value],
        selected: view.style === value,
        onSelect: () => onChange({ agentUsageStyle: value }),
      })),
    }] : []),
    ...(controls.ringStyle ? [{
      key: "ringStyle",
      label: text.groups.ringStyle,
      selection: "radio" as const,
      keepOpen: true,
      items: AGENT_USAGE_RING_STYLES.map((value): RowMenuItem => ({
        key: `ring-style-${value}`,
        label: text.ringStyles[value],
        selected: (view.ringStyle ?? "hoverExpand") === value,
        onSelect: () => onChange({ agentUsageRingStyle: value }),
      })),
    }] : []),
    {
      key: "show",
      label: text.groups.show,
      selection: "radio",
      keepOpen: true,
      items: AGENT_USAGE_SHOWS.map((value): RowMenuItem => ({
        key: `show-${value}`,
        label: text.shows[value],
        selected: (view.show ?? "used") === value,
        onSelect: () => onChange({ agentUsageShow: value }),
      })),
    },
    ...(sources.length > 1 || sources.some((item) => !shown(item)) ? [{
      key: "sources",
      label: text.groups.sources,
      selection: "checkbox" as const,
      keepOpen: true,
      items: sources.map((item) => toggle(item, sources)),
    }] : []),
    {
      key: "fields",
      label: text.groups.fields,
      selection: "checkbox",
      keepOpen: true,
      items: [
        ...AGENT_USAGE_COLUMNS.map((item) => toggle(item, AGENT_USAGE_COLUMNS)),
        ...(controls.tightest ? [{ key: "tightest", label: text.tightest, selected: view.tightest, onSelect: () => onChange({ agentUsageTightest: !view.tightest }) }] : []),
        ...(controls.reset ? [{ key: "reset", label: text.reset, selected: view.reset !== "off", onSelect: () => onChange({ agentUsageReset: view.reset === "off" ? "tightest" : "off" }) }] : []),
      ],
    },
    ...(onOpenOverview ? [{
      key: "overview",
      items: [{
        key: "open-overview",
        label: text.overview,
        icon: <LayoutGrid size={13} strokeWidth={2} aria-hidden="true" />,
        onSelect: onOpenOverview,
      }],
    }] : []),
  ];
  const hasCustom = view.hidden.length > 0 || view.tightest || (view.show ?? "used") !== "used";

  return (
    <span className="agent-usage__menu">
      <RowMenu label={text.menu} groups={groups} buttonClassName="island-view-pill agent-usage__menu-button">
        <ViewPillContent
          icon={<SlidersHorizontal size={12} strokeWidth={2} aria-hidden="true" />}
          label={text.layouts[layout]}
          activeDot={hasCustom}
        />
      </RowMenu>
    </span>
  );
}
