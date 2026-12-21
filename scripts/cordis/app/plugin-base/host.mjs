export const APP_HOST_EXTENSIONS = Object.freeze([]);
export const APP_RENAMED = Object.freeze({});
export const APP_RENAMED_SPECS = Object.freeze({});
export const STAGE_ENV_VAR = "CORDIS_BUILTIN_MIGRATION_STAGE";
export const resolveCommandViewHandoff = null;
export const installRemoteExtensions = () => () => {};
export const invokeRemoteCallback = (ext, rawArgs) => (typeof ext === "function" ? ext(rawArgs) : ext?.handler?.(rawArgs));
export const LEGACY_SEAM_SUNSET_VERSION = "0.5.0";
export const installRemoteSeams = () => ({ sync() {}, dispose() {} });
