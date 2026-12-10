export type FoldCandidate<Name extends string> = { name: Name; open: boolean; height: number; holdsActive: boolean };

export function foldToFit<Name extends string>(groups: readonly FoldCandidate<Name>[], overflow: number): Name[] {
  if (overflow <= 0) return [];
  const candidates = groups.filter((group) => group.open && !group.holdsActive && group.height > 0).sort((left, right) => right.height - left.height);
  const picked: Name[] = [];
  let left = overflow;
  for (const group of candidates) {
    if (left <= 0) break;
    picked.push(group.name);
    left -= group.height;
  }
  return picked;
}
