import { lazy, useEffect } from "react";
import { defineSlot, type IslandPageMeta } from "../../plugin-kernel/slots";
import { askIsland, setAskShown } from "./islandState";
import { OWNER } from "./owner.ts";
import { ASK_PAGE, islandPage } from "./page.ts";

const AskPanel = lazy(() => import("../AskPanel").then((m) => ({ default: m.AskPanel })));

type AskPageProps = { mode: string; page: string };

const pageSlot = defineSlot<AskPageProps, IslandPageMeta<Readonly<Record<string, unknown>>>>("island.page/v1");

function AskPage({ mode, page }: AskPageProps) {
  const island = askIsland.use();
  const visible = mode === "expanded" && page === ASK_PAGE;
  useEffect(() => {
    setAskShown(visible);
    return () => setAskShown(false);
  }, [visible]);
  if (!island) return null;
  return <AskPanel visible={visible} openedAt={island.openedAt} prefill={island.text} openTranslationSettings={island.openTranslationSettings} />;
}

pageSlot.add({ ...islandPage, component: AskPage }, OWNER);
