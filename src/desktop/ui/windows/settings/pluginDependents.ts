export interface DependentPlugin {
  id: string;
  title: string;
  enabled: boolean;
  range: string;
  managed: boolean;
}

export interface PluginDependents {
  required: DependentPlugin[];
  enhanced: DependentPlugin[];
}

export interface DependentCandidate {
  id: string;
  title: string;
  enabled: boolean;
  managed?: boolean;
  requires?: Readonly<Record<string, string>> | null;
  enhances?: Readonly<Record<string, string>> | null;
}

function sortDependents(list: DependentPlugin[]): DependentPlugin[] {
  return list.sort((a, b) => Number(b.enabled) - Number(a.enabled) || a.title.localeCompare(b.title));
}

export function findPluginDependents(
  targetId: string,
  candidates: readonly DependentCandidate[],
  mode: "disable" | "uninstall",
): PluginDependents {
  const required: DependentPlugin[] = [];
  const enhanced: DependentPlugin[] = [];
  for (const candidate of candidates) {
    if (!candidate.id || candidate.id === targetId) continue;
    if (mode === "disable" && !candidate.enabled) continue;
    const managed = candidate.managed !== false;
    if (candidate.requires && Object.prototype.hasOwnProperty.call(candidate.requires, targetId)) {
      required.push({
        id: candidate.id,
        title: candidate.title || candidate.id,
        enabled: candidate.enabled,
        range: candidate.requires[targetId],
        managed,
      });
      continue;
    }
    if (candidate.enhances && Object.prototype.hasOwnProperty.call(candidate.enhances, targetId)) {
      enhanced.push({
        id: candidate.id,
        title: candidate.title || candidate.id,
        enabled: candidate.enabled,
        range: candidate.enhances[targetId],
        managed,
      });
    }
  }
  return {
    required: sortDependents(required),
    enhanced: sortDependents(enhanced),
  };
}

export function hasPluginDependents(dependents: PluginDependents): boolean {
  return dependents.required.length > 0 || dependents.enhanced.length > 0;
}
