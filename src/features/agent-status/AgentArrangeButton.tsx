import { ArrowDownUp, LayoutGrid } from "lucide-react";
import { DisplayPopover, type DisplayPopoverRow, type DisplayPopoverToggle } from "../../components/list/DisplayPopover";
import { ViewPill } from "../../components/list/ViewPill";
import { useTranslation } from "../../i18n";
import "./AgentArrangeButton.css";
import { AGENT_CARD_EFFECTS, AGENT_SESSION_GROUPS, AGENT_SESSION_SORTS, AGENT_SESSION_VIEWS, DEFAULT_AGENT_SETTINGS } from "./agentSettings";
import type { AgentCardEffects, AgentSessionGroup, AgentSessionSort, AgentSessionView } from "./agentSettings";

function optionsOf<T extends string>(values: readonly T[], labels: Record<T, string>) {
  return values.map((value) => ({ value, label: labels[value] }));
}

export function AgentArrangeButton({
  view,
  sort,
  group,
  cardEffects,
  hideFinished,
  onChange,
}: {
  view?: AgentSessionView;
  sort: AgentSessionSort;
  group: AgentSessionGroup;
  cardEffects?: AgentCardEffects;
  hideFinished?: boolean;
  onChange: (patch: {
    agentSessionView?: AgentSessionView;
    agentSessionSort?: AgentSessionSort;
    agentSessionGroup?: AgentSessionGroup;
    agentCardEffects?: AgentCardEffects;
    agentHideFinished?: boolean;
  }) => void;
}) {
  const t = useTranslation();
  const text = t.agent.sessions.arrange;
  const triggerLabel = view ? `${text.label} · ${text.viewOptions[view]}` : text.label;

  const rows: DisplayPopoverRow[] = [
    ...(view ? [{
      key: "view",
      title: text.view,
      value: view,
      options: optionsOf(AGENT_SESSION_VIEWS, text.viewOptions),
      onSelect: (next: string) => onChange({ agentSessionView: next as AgentSessionView }),
    }] : []),
    {
      key: "sort",
      title: text.sort,
      value: sort,
      options: optionsOf(AGENT_SESSION_SORTS, text.sortOptions),
      onSelect: (next: string) => onChange({ agentSessionSort: next as AgentSessionSort }),
    },
    {
      key: "group",
      title: text.group,
      value: group,
      options: optionsOf(AGENT_SESSION_GROUPS, text.groupOptions),
      onSelect: (next: string) => onChange({ agentSessionGroup: next as AgentSessionGroup }),
    },
    ...(cardEffects !== undefined ? [{
      key: "effects",
      title: text.effects,
      value: cardEffects,
      options: optionsOf(AGENT_CARD_EFFECTS, text.effectsOptions),
      onSelect: (next: string) => onChange({ agentCardEffects: next as AgentCardEffects }),
    }] : []),
  ];

  const toggles: DisplayPopoverToggle[] = hideFinished !== undefined
    ? [{
        key: "hide-finished",
        label: text.hideFinished,
        checked: hideFinished,
        onToggle: () => onChange({ agentHideFinished: !hideFinished }),
      }]
    : [];

  const hasNonDefault =
    (view !== undefined && view !== DEFAULT_AGENT_SETTINGS.agentSessionView)
    || sort !== DEFAULT_AGENT_SETTINGS.agentSessionSort
    || group !== DEFAULT_AGENT_SETTINGS.agentSessionGroup
    || (cardEffects !== undefined && cardEffects !== DEFAULT_AGENT_SETTINGS.agentCardEffects)
    || Boolean(hideFinished);

  const onReset = () => onChange({
    ...(view !== undefined ? { agentSessionView: DEFAULT_AGENT_SETTINGS.agentSessionView } : {}),
    agentSessionSort: DEFAULT_AGENT_SETTINGS.agentSessionSort,
    agentSessionGroup: DEFAULT_AGENT_SETTINGS.agentSessionGroup,
    ...(cardEffects !== undefined ? { agentCardEffects: DEFAULT_AGENT_SETTINGS.agentCardEffects } : {}),
    ...(hideFinished !== undefined ? { agentHideFinished: DEFAULT_AGENT_SETTINGS.agentHideFinished } : {}),
  });

  return (
    <DisplayPopover
      label={text.label}
      rows={rows}
      toggles={toggles}
      reset={{ label: text.reset, visible: hasNonDefault, onReset }}
      className="agent-arrange"
      menuClassName="agent-arrange__menu"
      rowClassName="agent-arrange__row"
      titleClassName="agent-arrange__title"
      optionClassName="agent-arrange__option"
      optionOnClassName="agent-arrange__option--on"
      toggleClassName="agent-arrange__toggle"
      toggleOnClassName="agent-arrange__toggle--on"
      renderTrigger={({ ref, open, toggle, openWithKeyboard }) => (
        view ? (
          <ViewPill
            triggerRef={ref}
            icon={<LayoutGrid size={12} strokeWidth={2} aria-hidden="true" />}
            label={text.viewOptions[view]}
            ariaLabel={triggerLabel}
            activeDot={Boolean(hideFinished)}
            open={open}
            popupRole="dialog"
            onPointerDown={(event) => event.stopPropagation()}
            onClick={(event) => {
              event.stopPropagation();
              toggle(event.detail === 0);
            }}
            onKeyDown={(event) => {
              if (!open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
                event.preventDefault();
                event.stopPropagation();
                openWithKeyboard();
              }
            }}
          />
        ) : (
          <button
            ref={ref}
            className={`icon-button${open ? " agent-arrange__button--open" : ""}`}
            type="button"
            aria-label={triggerLabel}
            title={triggerLabel}
            aria-haspopup="dialog"
            aria-expanded={open}
            onPointerDown={(event) => event.stopPropagation()}
            onClick={(event) => {
              event.stopPropagation();
              toggle(event.detail === 0);
            }}
            onKeyDown={(event) => {
              if (!open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
                event.preventDefault();
                event.stopPropagation();
                openWithKeyboard();
              }
            }}
          >
            <ArrowDownUp size={16} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
          </button>
        )
      )}
    />
  );
}
