import type { Plugin } from "vite";

export declare function collectStartupLucideIconGroups(root?: string): {
  shared: Set<string>;
  island: Set<string>;
};
export declare function createManualChunks(root?: string): (id: string) => string | undefined;
export declare function pluginBundlesPlugin(): Plugin;
