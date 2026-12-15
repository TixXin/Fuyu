/// <reference types="vite/client" />

declare module "lucide-react/dist/esm/icons/index.mjs" {
  const icons: Record<string, unknown>;
  export = icons;
}

declare module "virtual:fuyu-release-dates" {
  const dates: Record<string, string>;
  export default dates;
}

declare module "virtual:fuyu-island-bundles" {
  export const preloadedIslandRoots: readonly string[];
  export const islandFeatureModules: Readonly<Record<string, () => Promise<unknown>>>;
}

declare module "virtual:fuyu-island-default" {
  const loaded: boolean;
  export default loaded;
}

declare module "virtual:fuyu-settings-bundles" {
  export const settingsFeatureModules: Readonly<Record<string, () => Promise<unknown>>>;
}
