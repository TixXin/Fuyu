import { defineSlot, type IslandWidgetMeta, type IslandWidgetProps } from "../../plugin-kernel/slots";
import { ActionsWidget } from "../island/ActionsWidget";
import { runPicked } from "./island";
import { actionsIsland } from "./islandState";
import { ACTIONS_WIDGET } from "./widgets.ts";

const widgetSlot = defineSlot<IslandWidgetProps, IslandWidgetMeta>("island.widget/v1");

function ActionsPanelWidget(props: IslandWidgetProps) {
  const island = actionsIsland.use();
  return <ActionsWidget {...props} onRun={runPicked} onManage={island?.openPage ?? null} />;
}

widgetSlot.add({ ...ACTIONS_WIDGET, component: ActionsPanelWidget }, ACTIONS_WIDGET.owner);
