export type IslandBackHandler = () => boolean | void;

export type IslandBackStack = {
  register: (handler: IslandBackHandler, depth?: number) => () => void;
  stepBack: () => boolean;
};

type BackEntry = {
  id: number;
  depth: number;
  handler: IslandBackHandler;
};

export function createIslandBackStack(): IslandBackStack {
  let nextId = 1;
  const entries: BackEntry[] = [];

  return {
    register(handler, depth = 0) {
      const entry: BackEntry = { id: nextId++, depth, handler };
      entries.push(entry);
      return () => {
        const index = entries.indexOf(entry);
        if (index >= 0) entries.splice(index, 1);
      };
    },
    stepBack() {
      const ordered = [...entries].sort((a, b) => b.depth - a.depth || b.id - a.id);
      for (const entry of ordered) {
        if (entry.handler() !== false) return true;
      }
      return false;
    },
  };
}
