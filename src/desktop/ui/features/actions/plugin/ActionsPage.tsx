import { ActionsPageView } from "../island/ActionsPageView";
import { togglePlace, usePicks } from "../island/picksStore.ts";
import { useIslandEntries } from "../island/useIslandEntries.ts";
import { actionsIsland } from "./islandState";
import { ACTIONS_PAGE } from "./page.ts";

export function ActionsPage({ mode, page }: { mode: string; page: string }) {
  const island = actionsIsland.use();
  const picks = usePicks();
  const { entries, unreadable } = useIslandEntries(mode === "expanded" && page === ACTIONS_PAGE);
  if (!island) return null;
  return <ActionsPageView island={island} entries={entries} unreadable={unreadable} picks={picks} onToggle={(place, id) => void togglePlace(place, id)} onSettings={island.openSettings} />;
}
