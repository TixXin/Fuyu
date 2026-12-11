import type { FileShelfSnapshot } from "@fuyu/plugin-services";
import type { BuiltinSurface } from "./surfaces.ts";

export const SHELF_OWNER = "builtin:file-shelf";
export const SHELF_SURFACE = "files";

export interface ShelfClient {
  list(): Promise<FileShelfSnapshot>;
}

export function phoneShelf({ items }: FileShelfSnapshot) {
  return { items: items.map(({ id, name, isDir, size, addedAt, pinned, missing }) => ({ id, name, isDir, size, addedAt, pinned, missing })) };
}

export function shelfSurface(shelf: ShelfClient): BuiltinSurface {
  return {
    plugin: SHELF_OWNER,
    surface: SHELF_SURFACE,
    title: { "zh-CN": "文件中转", en: "File shelf" },
    card: null,
    events: [],
    methods: {
      list: { level: "read", run: async () => phoneShelf(await shelf.list()) },
    },
  };
}
