import { APP_WINDOW_SHELLS } from "../app/host.mjs";
import { issuePluginWindowToken, pluginCall, pluginWindowSnapshot, shellSnapshot, shownStatus, windowAccess } from "./plugin-window-calls.mjs";

const appShell = (window) => (typeof window === "string" && Object.hasOwn(APP_WINDOW_SHELLS, window) ? APP_WINDOW_SHELLS[window] : null);

export function shellWindowSnapshot(host, windows, caller) {
  const { window, windowId } = caller;
  const shell = appShell(window);
  if (!shell) return pluginWindowSnapshot(host, windows, caller);
  return shellSnapshot(host, windows, shell.view(host), { window, windowId, owner: window });
}

export function boundCall(call) {
  const shell = call.shell ? appShell(call.window) : null;
  return shell ? shell.call(call) : pluginCall(call);
}

export function followShells(windows, statuses) {
  const isOff = (plugins, plugin) => windowAccess(plugins, plugin) === "off";
  const keyOf = (plugins) => JSON.stringify(plugins.map((status) => [shownStatus(status), isOff([status], status.id)]));
  let last = keyOf(statuses);
  return (plugins) => {
    const key = keyOf(plugins);
    if (key === last) return;
    last = key;
    windows.refreshShells();
    windows.revokeShells((plugin) => isOff(plugins, plugin));
  };
}

export function issueShellToken(host, windows, params) {
  if (params?.window === undefined) return issuePluginWindowToken(host, windows, params);
  const { window, windowId } = params;
  if (!appShell(window) || typeof windowId !== "string" || !windowId) {
    throw Object.assign(new Error("window.issue needs { plugin, windowId }, or { window, windowId } for a window with its own shell"), { code: "bad-params" });
  }
  return { port: windows.port, token: windows.issueWindowToken({ window, windowId, owner: window, plugin: null, shell: true }) };
}
