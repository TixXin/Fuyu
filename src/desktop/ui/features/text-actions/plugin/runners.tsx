import { useEffect, useMemo, useState } from "react";
import { textActionsV1 } from "@fuyu/plugin-services";
import { defineSlot } from "../../plugin-kernel/slots";
import { windowServices } from "../../plugin-kernel/services";
import { textActionsIsland } from "./islandState";
import { OWNER } from "./owner.ts";
import { TEXT_ACTIONS_PAGE } from "./page.ts";

type RunnerProps = {
  openIslandPage: (page: string) => void;
  openSettings: (section: "aiServices") => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const textActions = windowServices.get(textActionsV1);

function TextActionsRunner({ openIslandPage, openSettings }: RunnerProps) {
  const [opened, setOpened] = useState({ at: 0, text: "", isUnsaved: false });
  useEffect(() => {
    const off = textActions.on("open", (event) => {
      setOpened({ at: Date.now(), text: typeof event?.text === "string" ? event.text : "", isUnsaved: event?.unsaved === true });
      openIslandPage(TEXT_ACTIONS_PAGE);
    });
    return () => void off();
  }, [openIslandPage]);
  textActionsIsland.useProvide(useMemo(() => ({
    openedAt: opened.at,
    text: opened.text,
    isUnsaved: opened.isUnsaved,
    openTranslationSettings: () => openSettings("aiServices"),
  }), [openSettings, opened]));
  return null;
}

runnerSlot.add({ id: "text-actions.runner", component: TextActionsRunner }, OWNER);
