import type { HostExtension } from "../host/index.mjs";

export interface AppPluginStatus {}

export interface AppHost {}

export declare const APP_HOST_EXTENSIONS: readonly HostExtension[];
export declare const APP_WINDOW_SHELLS: Readonly<Record<string, { view(host: any): any; call(call: any): unknown }>>;
export declare const APP_RENAMED: Readonly<Record<string, string>>;
export declare const APP_RENAMED_SPECS: Readonly<Record<string, {
  readonly oldId: string;
  readonly target: string;
  readonly stage: 1 | 2 | 3;
  readonly requiredServices: readonly string[];
  readonly shortcutSettings?: Readonly<Record<string, string>>;
}>>;
export declare const STAGE_ENV_VAR: string;
