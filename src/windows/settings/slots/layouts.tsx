import { settingsLayouts, type SettingsLayoutProps } from "../../../features/plugin-kernel/settingsSlots";
import type { SettingsCategory } from "../categories";
import { IslandFirstLayout } from "../island-first/IslandFirstLayout";
import { ISLAND_HOME } from "../island-first/groups";
import { LayoutEditor } from "../LayoutEditor";
import { useBuiltinSettingsLayout } from "./builtinLayoutContext";

function ClassicBuiltinLayout(props: SettingsLayoutProps) {
  const builtin = useBuiltinSettingsLayout();
  return (
    <LayoutEditor
      category={props.activeCategory as SettingsCategory}
      hidden={builtin.hidden}
      whatsNew={builtin.whatsNew}
      entering={props.env.entering}
      motion={builtin.motion}
      titleAction={props.titleAction}
      layoutSwitch={props.layoutSwitch}
      onCategoryChange={props.onSelectCategory}
    >
      {props.children}
    </LayoutEditor>
  );
}

function IslandBuiltinLayout(props: SettingsLayoutProps) {
  const builtin = useBuiltinSettingsLayout();
  return (
    <IslandFirstLayout
      category={props.activeCategory as SettingsCategory}
      hidden={builtin.hidden}
      whatsNew={builtin.whatsNew}
      titleAction={props.titleAction}
      entering={props.env.entering}
      motion={builtin.motion}
      settings={builtin.settings}
      switches={builtin.switches}
      available={builtin.available}
      layoutSwitch={props.layoutSwitch}
      onCategoryChange={props.onSelectCategory}
      onSettingsChange={builtin.onSettingsChange}
    >
      {props.children}
    </IslandFirstLayout>
  );
}

settingsLayouts.add({
  id: "classic",
  order: -2,
  defaultSize: { width: 980, height: 720 },
  initialCategory: "overview",
  component: ClassicBuiltinLayout,
});

settingsLayouts.add({
  id: "island",
  order: -1,
  defaultSize: { width: 1120, height: 760 },
  initialCategory: ISLAND_HOME,
  component: IslandBuiltinLayout,
});
