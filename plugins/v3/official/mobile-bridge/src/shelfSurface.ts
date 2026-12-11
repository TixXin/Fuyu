import type { FileShelfSnapshot } from "@fuyu/plugin-services";
import { fileLimit, phoneFile, type ShelfTransfers } from "./shelfTransfer.ts";
import type { BuiltinSurface } from "./surfaces.ts";

export const SHELF_OWNER = "builtin:file-shelf";
export const SHELF_SURFACE = "files";

export interface ShelfClient {
  list(): Promise<FileShelfSnapshot>;
}

export function phoneShelf({ items }: FileShelfSnapshot) {
  return { items: items.map(phoneFile) };
}

export function shelfSurface(shelf: ShelfClient, transfers: ShelfTransfers): BuiltinSurface {
  return {
    plugin: SHELF_OWNER,
    surface: SHELF_SURFACE,
    title: { "zh-CN": "文件中转", en: "File shelf" },
    card: null,
    events: [],
    methods: {
      list: { level: "read", run: async (_params, caller) => ({ ...phoneShelf(await shelf.list()), maxBytes: fileLimit(caller.link) }) },
      put: { level: "write", bucket: "discrete", run: (params, caller) => transfers.put(params, caller) },
      putChunk: { level: "write", stream: true, run: (params, caller) => transfers.putChunk(params, caller) },
      putDone: { level: "write", stream: true, run: (params, caller) => transfers.putDone(params, caller) },
      putCancel: { level: "write", stream: true, run: (params, caller) => transfers.putCancel(params, caller) },
      fetch: { level: "read", run: (params, caller) => transfers.fetch(params, caller) },
      fetchChunk: { level: "read", stream: true, run: (params, caller) => transfers.fetchChunk(params, caller) },
      fetchDone: { level: "read", stream: true, run: (params, caller) => transfers.fetchDone(params, caller) },
    },
  };
}
