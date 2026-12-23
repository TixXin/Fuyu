import { lazy } from "react";
import { defineSlot, type IslandPageMeta } from "../../plugin-kernel/slots";
import { textActionsIsland } from "./islandState";
import { OWNER } from "./owner.ts";
import { islandPage, TEXT_ACTIONS_PAGE } from "./page.ts";

const TextActionsPanel = lazy(() => import("../TextActionsPanel").then((m) => ({ default: m.TextActionsPanel })));

type TextActionsPageProps = { mode: string; page: string };

const pageSlot = defineSlot<TextActionsPageProps, IslandPageMeta<Readonly<Record<string, unknown>>>>("island.page/v1");

function TextActionsPage({ mode, page }: TextActionsPageProps) {
  const island = textActionsIsland.use();
  if (!island) return null;
  return <TextActionsPanel visible={mode === "expanded" && page === TEXT_ACTIONS_PAGE} openedAt={island.openedAt} text={island.text} isUnsaved={island.isUnsaved} openTranslationSettings={island.openTranslationSettings} />;
}

pageSlot.add({ ...islandPage, component: TextActionsPage }, OWNER);
