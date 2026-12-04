import type { Issue } from "./index.mjs";

/** One row of the app's interface table (`INTERFACES` in the protocol). */
export interface InterfaceEntry {
  readonly kind: string;
  readonly since: string;
  readonly experimental?: true;
  readonly experimentalAs?: string;
  readonly module?: string;
  readonly deprecated?: { readonly since: string; readonly use?: string; readonly note?: string };
}
/** Where a package.json uses one of the app's interfaces: an inject, a slot, or a shared module window code imports. */
export interface InterfaceUse {
  name: string;
  path: string;
  required: boolean;
  injected?: true;
  module?: string;
}
export interface CompatOptions {
  appKey?: string;
  /** Shared modules the window code imports, as a build reports them in `sharedModules`. */
  modules?: string[];
  /** Defaults to `INTERFACES` from the protocol. */
  interfaces?: Readonly<Record<string, InterfaceEntry>>;
  /** The oldest app version that runs plugins at all; ranges reaching lower count from here. Defaults to the floor of what create-fuyu-plugin writes. */
  floor?: string | null;
}
export declare function interfaceUses(pkg: unknown, options?: CompatOptions): InterfaceUse[];
/** `engines-too-low` errors for required interfaces newer than the engines floor, and `deprecated` warnings. */
export declare function checkCompat(pkg: unknown, options?: CompatOptions): { errors: Issue[]; warnings: Issue[] };
/** The oldest app version that has every required interface the package.json names (at least the floor). */
export declare function neededVersion(pkg: unknown, options?: CompatOptions): string | null;
/** Names that are not experimental, including the names graduated interfaces had in `experimental`. */
export declare function stableNames(interfaces?: CompatOptions["interfaces"]): string[];
export declare function engineFloor(engine?: string | null): string | null;
