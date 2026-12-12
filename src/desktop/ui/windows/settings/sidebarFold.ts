export type FoldCandidate<Name extends string> = { name: Name; open: boolean; height: number; holdsActive: boolean };

export function foldToFit<Name extends string>(groups: readonly FoldCandidate<Name>[], overflow: number, order: readonly Name[]): Name[] {
  const picked: Name[] = [];
  let left = overflow;
  for (const name of order) {
    if (left <= 0) break;
    const group = groups.find((candidate) => candidate.name === name);
    if (!group?.open || group.holdsActive || group.height <= 0) continue;
    picked.push(name);
    left -= group.height;
  }
  return picked;
}
