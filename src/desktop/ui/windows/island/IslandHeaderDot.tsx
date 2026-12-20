import type { ReactNode } from "react";
import type { IslandBadgeContribution } from "../../features/plugin-kernel/islandContributions";
import type { IslandPage } from "./types";
import type { usePageHoverSwitch } from "./usePageHoverSwitch";
import type { SpotlightProps } from "./usePluginSpotlight";

export interface IslandHeaderDotProps {
  target: IslandPage;
  active: boolean;
  external: boolean;
  named: boolean;
  ariaLabel: string;
  badge?: IslandBadgeContribution;
  spotlight?: SpotlightProps;
  hoverProps: ReturnType<ReturnType<typeof usePageHoverSwitch>>;
  icon: ReactNode;
  onSelect: (target: IslandPage) => void;
}

export function IslandHeaderDot({
  target,
  active,
  external,
  named,
  ariaLabel,
  badge,
  spotlight,
  hoverProps,
  icon,
  onSelect,
}: IslandHeaderDotProps) {
  const kind = external ? "dot-button--plugin" : named ? "dot-button--custom" : `dot-button--${target}`;
  const tone = badge?.tone ? ` dot-button__badge--${badge.tone}` : "";
  const fullAria = badge?.label ? `${ariaLabel} · ${badge.label}` : ariaLabel;
  return (
    <button
      className={`dot-button ${kind}${active ? " dot-button--active" : ""}`}
      type="button"
      data-page={named ? target : undefined}
      data-has-badge={badge ? "true" : undefined}
      {...spotlight}
      aria-label={fullAria}
      aria-pressed={active}
      {...hoverProps}
      onClick={(event) => {
        event.stopPropagation();
        onSelect(target);
      }}
    >
      {icon}
      {badge ? (
        badge.text ? (
          <span className={`dot-button__badge dot-button__badge--text${tone}`} aria-hidden="true">
            {badge.text}
          </span>
        ) : (
          <span className={`dot-button__badge dot-button__badge--dot${tone}`} aria-hidden="true" />
        )
      ) : null}
    </button>
  );
}
