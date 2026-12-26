import { StickyIslandPreview } from "./StickyIslandPreview";
import { SizeSettingsSection } from "./sections/LayoutSettingsSection";
import { PositionSettingsSection } from "./sections/PositionSettingsSection";
import type { IslandSettings } from "../../lib/settings/types";
import { requestIslandPositionReset, requestPanelPreview } from "./storage";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import type { SettingsPageProps } from "./slots/categorySlot";
import { settingsSections } from "./slots/sectionSlot";

export type AppearanceTab = "appearance";

type AppearanceSectionProps = {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onOpenDesktopWidgetMarket?: () => void;
  onOpenRow?: SettingsPageProps["onOpenRow"];
};

function PositionSection({ settings, onSettingsChange, onOpenRow }: AppearanceSectionProps) {
  return (
    <PositionSettingsSection
      settings={settings}
      onSettingsChange={onSettingsChange}
      onResetPosition={requestIslandPositionReset}
      onOpenRow={onOpenRow}
    />
  );
}

function SizeSection({ settings, onSettingsChange }: AppearanceSectionProps) {
  return (
    <SizeSettingsSection
      settings={settings}
      onSettingsChange={onSettingsChange}
      onPreviewIsland={(expanded) => requestPanelPreview(expanded ? "expanded" : "collapsed")}
    />
  );
}

const sections = settingsSections<AppearanceSectionProps, AppearanceTab>();

sections.add({ id: "appearance.position", category: "appearance", order: 5, component: PositionSection });
sections.add({ id: "appearance.size", category: "appearance", order: 10, component: SizeSection });

export function AppearanceSettingsPage({ tab, ...props }: AppearanceSectionProps & { tab: AppearanceTab }) {
  return (
    <>
      <StickyIslandPreview settings={props.settings} onOpenRow={props.onOpenRow} />
      <SlotView slot={sections} group={tab} props={props} />
    </>
  );
}
