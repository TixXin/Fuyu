export interface RollupManualChunkMeta {
  getModuleInfo(moduleId: string): {
    id: string;
    isEntry?: boolean;
    importedIds: readonly string[];
    dynamicallyImportedIds: readonly string[];
  } | null;
  getModuleIds(): IterableIterator<string>;
}

export function createLeafChunker(rootDir?: string): (cleanId: string, meta?: RollupManualChunkMeta) => string | undefined;
