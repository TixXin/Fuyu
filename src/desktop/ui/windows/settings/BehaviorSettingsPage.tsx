import { ExpandSettingsSection } from "./sections/ExpandSettingsSection";
import { GameModeSettingsSection } from "./sections/GameModeSettingsSection";
import { MotionSettingsSection } from "./sections/MotionSettingsSection";
import { PowerModeSettingsSection } from "./sections/PowerModeSettingsSection";
import { TuckSettingsSection } from "./sections/TuckSettingsSection";
import type { IslandSettings } from "../../lib/settings/types";
import { SystemAlertsGroup } from "./SystemAlertsGroup";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { settingsSections } from "./slots/sectionSlot";

type BehaviorSectionProps = {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onOpenPageKeys: () => void;
};

export type BehaviorTab = "behavior" | "behaviorMotion" | "behaviorTuck" | "behaviorPower" | "behaviorAlerts";

const sections = settingsSections<BehaviorSectionProps, BehaviorTab>();

sections.add({ id: "behavior.expand", category: "behavior", order: 10, component: ExpandSettingsSection });
sections.add({ id: "behaviorMotion.motion", category: "behaviorMotion", order: 10, component: MotionSettingsSection });
sections.add({ id: "behavior.game-mode", category: "behaviorPower", order: 20, component: GameModeSettingsSection });
sections.add({ id: "behavior.power-mode", category: "behaviorPower", order: 25, component: PowerModeSettingsSection });
sections.add({ id: "behaviorTuck.tuck", category: "behaviorTuck", order: 10, component: TuckSettingsSection });
sections.add({ id: "behaviorAlerts.system", category: "behaviorAlerts", order: 10, component: SystemAlertsGroup });

export function BehaviorSettingsPage({ tab, ...props }: BehaviorSectionProps & { tab: BehaviorTab }) {
  return <SlotView slot={sections} group={tab} props={props} />;
}
