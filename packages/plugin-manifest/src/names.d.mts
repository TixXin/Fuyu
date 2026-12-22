export declare const SERVICE_NAME: RegExp;
export declare const SCOPED_PLUGIN_NAME: RegExp;
export declare const MAX_PLUGIN_NAME_LENGTH: number;
export declare const RESERVED_HOST_SCOPES: readonly string[];
export declare const BUILTIN_SLOT_NAMES: readonly string[];
export declare const LEGACY_SLOT_OWNERS: Readonly<Record<string, readonly string[]>>;

export interface PluginName {
  scope: string | null;
  name: string;
}

export interface RepositoryRef {
  host: string;
  owner: string;
  repo: string;
}

export declare function isReservedHostScope(scope: unknown): boolean;
export declare function slotScopeOf(name: unknown): string | null;
export declare function parsePluginName(name: unknown): PluginName | null;
export declare function parseRepository(repository: unknown): RepositoryRef | null;
export declare function serviceScope(pluginName: unknown): string | null;
export declare function ownsService(pluginName: unknown, service: unknown): boolean;
export declare function canDeclareSlotPoint(
  pluginName: unknown,
  slotName: unknown,
  options?: { builtin?: boolean; official?: boolean; officialScope?: string; slotGrants?: Readonly<Record<string, readonly string[]>> },
): boolean;
export declare function checkPluginName(
  name: string,
  repository: unknown,
  options?: { officialScope?: string; official?: boolean; builtin?: boolean },
): { code: string; message: string } | null;
