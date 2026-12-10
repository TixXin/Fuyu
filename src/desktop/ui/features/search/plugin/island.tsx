import { lazy, useEffect } from "react";
import { defineSlot, type IslandPageMeta } from "../../plugin-kernel/slots";
import { searchIsland, setSearchShown } from "./islandState";
import { OWNER } from "./owner.ts";
import { islandPage, SEARCH_PAGE } from "./page.ts";

const SearchPanel = lazy(() => import("../SearchPanel").then((m) => ({ default: m.SearchPanel })));

type SearchPageProps = { mode: string; page: string };

const pageSlot = defineSlot<SearchPageProps, IslandPageMeta<Readonly<Record<string, unknown>>>>("island.page/v1");

function SearchPage({ mode, page }: SearchPageProps) {
  const island = searchIsland.use();
  const visible = mode === "expanded" && page === SEARCH_PAGE;
  useEffect(() => {
    setSearchShown(visible);
    return () => setSearchShown(false);
  }, [visible]);
  if (!island) return null;
  return <SearchPanel visible={visible} openedAt={island.openedAt} query={island.query} collapse={island.collapse} openPage={island.openPage} openMarket={island.openMarket} />;
}

pageSlot.add({ ...islandPage, component: SearchPage }, OWNER);
