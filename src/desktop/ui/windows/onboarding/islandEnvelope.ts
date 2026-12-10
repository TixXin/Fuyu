import type { IslandSpot } from "./api";

function intersects(a: IslandSpot, b: IslandSpot): boolean {
  return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

export function rememberOpenIsland(memory: IslandSpot | null, spot: IslandSpot | null): IslandSpot | null {
  if (!spot) return null;
  if (spot.expanded) return spot;
  return memory && intersects(memory, spot) ? memory : null;
}

export function islandEnvelope(spot: IslandSpot | null, memory: IslandSpot | null): IslandSpot | null {
  if (!spot || !memory || spot.expanded) return spot;
  const x = Math.min(spot.x, memory.x);
  const y = Math.min(spot.y, memory.y);
  const right = Math.max(spot.x + spot.width, memory.x + memory.width);
  const bottom = Math.max(spot.y + spot.height, memory.y + memory.height);
  return { x, y, width: right - x, height: bottom - y, expanded: true };
}
