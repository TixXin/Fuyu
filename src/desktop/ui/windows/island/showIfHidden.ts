import { islandWindowVisible, showReadyIsland } from "./api";

export async function showIfHidden() {
  const visible = await islandWindowVisible().catch(() => true);
  if (!visible) await showReadyIsland();
}
