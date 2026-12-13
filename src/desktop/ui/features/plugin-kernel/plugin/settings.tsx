import { settingsSections } from "../settingsSlots";
import { CollapsedGesturesSection } from "../CollapsedGesturesSection";

const sections = settingsSections<object, "behavior">();

sections.add({
  id: "behavior.collapsed-gestures",
  category: "behavior",
  order: 20,
  component: CollapsedGesturesSection,
});
