import { createElement } from "react";

function SampleNoteWidget(props) {
  const title = typeof props?.config?.title === "string" ? props.config.title : "Desktop Note";
  return createElement(
    "div",
    {
      "data-sample-note-instance": props?.instanceId ?? "",
      "data-sample-note-chrome": props?.chrome ?? "glass",
    },
    createElement("strong", { "data-sample-note-title": "true" }, title),
  );
}

export default function apply(ctx) {
  ctx.slots.add("desktop.widget/v1", {
    id: "sample-note",
    label: { "zh-CN": "桌面便签", en: "Desktop Note" },
    sizes: ["s", "m"],
    defaultSize: "s",
    defaultChrome: "glass",
    multipleInstances: true,
    component: SampleNoteWidget,
  });
}
