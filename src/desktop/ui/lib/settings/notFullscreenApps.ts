import { appToAddProblem, normalizeAppList } from "./gameModeApps.ts";

export type NotFullscreenApp = { process: string; name: string };

export function normalizeNotFullscreenApps(value: unknown): NotFullscreenApp[] {
  return normalizeAppList(value, (app) => app);
}

export function addNotFullscreenApp(apps: readonly NotFullscreenApp[], process: string, name = ""): NotFullscreenApp[] {
  if (appToAddProblem(apps, process)) return [...apps];
  return normalizeNotFullscreenApps([...apps, { process, name: name || process }]);
}
