import { useEffect, useMemo, useState } from "react";
import { askV1 } from "@fuyu/plugin-services";
import { defineSlot } from "../../plugin-kernel/slots";
import { windowServices } from "../../plugin-kernel/services";
import { askIsland, isAskShown } from "./islandState";
import { OWNER } from "./owner.ts";
import { ASK_PAGE } from "./page.ts";

type RunnerProps = {
  openIslandPage: (page: string) => void;
  collapseIsland: () => void;
  openSettings: (section: "translation") => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const ask = windowServices.get(askV1);

function AskRunner({ openIslandPage, collapseIsland, openSettings }: RunnerProps) {
  const [opened, setOpened] = useState({ at: 0, text: "" });
  useEffect(() => {
    const off = ask.on("open", (event) => {
      const text = typeof event?.text === "string" ? event.text : "";
      if (isAskShown() && !text) {
        collapseIsland();
        return;
      }
      setOpened({ at: Date.now(), text });
      openIslandPage(ASK_PAGE);
    });
    return () => void off();
  }, [collapseIsland, openIslandPage]);
  askIsland.useProvide(useMemo(() => ({
    openedAt: opened.at,
    text: opened.text,
    collapse: collapseIsland,
    openTranslationSettings: () => openSettings("translation"),
  }), [collapseIsland, openSettings, opened]));
  return null;
}

runnerSlot.add({ id: "ask.runner", component: AskRunner }, OWNER);
