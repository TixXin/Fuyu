import { useEffect, useMemo, useState } from "react";
import { searchV1 } from "@fuyu/plugin-services";
import { defineSlot } from "../../plugin-kernel/slots";
import { windowServices } from "../../plugin-kernel/services";
import { isSearchShown, searchIsland } from "./islandState";
import { OWNER } from "./owner.ts";
import { SEARCH_PAGE } from "./page.ts";

type RunnerProps = {
  openIslandPage: (page: string) => void;
  collapseIsland: () => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const search = windowServices.get(searchV1);

function SearchRunner({ openIslandPage, collapseIsland }: RunnerProps) {
  const [opened, setOpened] = useState({ at: 0, query: "" });
  useEffect(() => {
    const off = search.on("open", (event) => {
      const query = typeof event?.query === "string" ? event.query : "";
      if (isSearchShown() && !query) {
        collapseIsland();
        return;
      }
      setOpened({ at: Date.now(), query });
      openIslandPage(SEARCH_PAGE);
    });
    return () => void off();
  }, [collapseIsland, openIslandPage]);
  searchIsland.useProvide(useMemo(() => ({ openedAt: opened.at, query: opened.query, collapse: collapseIsland, openPage: openIslandPage }), [collapseIsland, openIslandPage, opened]));
  return null;
}

runnerSlot.add({ id: "search.runner", component: SearchRunner }, OWNER);
