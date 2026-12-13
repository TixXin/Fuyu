export const APP_HOST_EXTENSIONS = Object.freeze([]);
export const resolveCommandViewHandoff = null;
export const installRemoteExtensions = () => () => {};
export const invokeRemoteCallback = (ext, rawArgs) => (typeof ext === "function" ? ext(rawArgs) : ext?.handler?.(rawArgs));
