import { SERVICE_CALLS } from "../protocol.mjs";

export const PLUGIN_WINDOW = "plugin-window";

const MAY_HAVE_WINDOWS = new Set(["running", "loading"]);
const OFF = new Set(["disabled", "auto-disabled", "safe-mode", "bisect", "restricted"]);

export const forbidden = (message) => Object.assign(new Error(message), { code: "forbidden" });

export function windowAccess(statuses, plugin) {
  const status = statuses.find(({ id }) => id === plugin);
  if (!status || OFF.has(status.state) || status.tier === "restricted" || status.heldClients?.length > 0) return "off";
  return MAY_HAVE_WINDOWS.has(status.state) ? "on" : "paused";
}

export const shownStatus = ({ id, state, displayName = null, icon = null }) => ({ id, state, displayName, icon });

function controlAll(rpc, plugin, action) {
  void rpc?.call("pluginKernel.windowControl", { pluginId: plugin, action })?.catch?.(() => null);
}

export function closePluginWindows(rpc, plugin) {
  controlAll(rpc, plugin, "closeAll");
}

export function releasePluginWindows(rpc, plugin) {
  controlAll(rpc, plugin, "release");
}

export function pluginWindowView(host, owner) {
  const points = host.slotPoints();
  const owned = new Set(Object.keys(points).filter((name) => points[name].owner === owner && points[name].surface === PLUGIN_WINDOW));
  const shown = ({ plugin, slots }) => plugin === owner || Boolean(slots?.some((slot) => owned.has(slot)));
  const clients = host.clients(PLUGIN_WINDOW).filter(shown);
  const dormantSlots = host.dormantSlots(PLUGIN_WINDOW).filter(shown);
  const used = new Set([...clients, ...dormantSlots].flatMap(({ slots }) => slots ?? []));
  const slotPoints = Object.fromEntries(Object.entries(points).filter(([name, point]) => point.owner === owner || used.has(name)));
  const plugins = new Set([owner, ...clients.map(({ plugin }) => plugin), ...dormantSlots.map(({ plugin }) => plugin)]);
  return { clients, dormantSlots, slotPoints, plugins };
}

export function shellSnapshot(host, windows, { clients, dormantSlots, slotPoints, plugins }, binding) {
  return {
    plugins: host
      .status()
      .filter(({ id }) => plugins.has(id))
      .map(shownStatus),
    clients: clients.map((entry) => ({ ...entry, token: windows.issueWindowToken({ ...binding, plugin: entry.plugin }) })),
    dormantSlots,
    slotPoints,
    services: host.services(),
    host: null,
    locale: host.locale.current(),
  };
}

export function pluginWindowSnapshot(host, windows, { plugin: owner, windowId }) {
  return shellSnapshot(host, windows, pluginWindowView(host, owner), { window: PLUGIN_WINDOW, windowId, owner });
}

export function issuePluginWindowToken(host, windows, params) {
  const { plugin, windowId } = params ?? {};
  if (typeof plugin !== "string" || !plugin || typeof windowId !== "string" || !windowId) {
    throw Object.assign(new Error("window.issue needs { plugin, windowId }"), { code: "bad-params" });
  }
  if (windowAccess(host.status(), plugin) !== "on") {
    throw Object.assign(new Error(`${plugin} is not running, so its windows get no token`), { code: "not-ready" });
  }
  return { port: windows.port, token: windows.issueWindowToken({ window: PLUGIN_WINDOW, windowId, owner: plugin, shell: true }) };
}

export function shellTask(host, method, params, window, plugin, allowed) {
  if (method !== "client.wake" && method !== "devlog.write") return null;
  allowed();
  return { value: method === "client.wake" ? host.wakeClient(plugin, window) : (host.devLog?.windowRecords(plugin, window, params?.records) ?? 0) };
}

function shellCall(host, extensionCall, method, params, window, owner) {
  const plugin = typeof params?.plugin === "string" && params.plugin ? params.plugin : owner;
  const allowed = () => {
    if (!pluginWindowView(host, owner).plugins.has(plugin)) throw forbidden(`the window of ${owner} cannot call ${method} for ${plugin}`);
  };
  const task = shellTask(host, method, params, window, plugin, allowed);
  if (task) return task;
  if (plugin === owner || SERVICE_CALLS.includes(method) || method === "plugin.call") return null;
  allowed();
  return extensionCall(method, params, window, plugin);
}

export function pluginCall({ host, extensionCall, method, params, window, plugin, shell, progress }) {
  const fromShell = shell ? shellCall(host, extensionCall, method, params, window, plugin) : null;
  if (fromShell) return fromShell.value;
  if (method === "plugin.call") {
    if (params?.plugin && params.plugin !== plugin) throw forbidden(`plugin ${plugin} cannot call window methods of ${params.plugin}`);
    return host.ctx.clients.call(plugin, params?.method, params?.params, window);
  }
  const handled = extensionCall(method, params, window, plugin);
  if (handled) return handled.value;
  if (SERVICE_CALLS.includes(method)) return host.serviceHub.windowCall(method, params, window, plugin, progress);
  throw forbidden(`plugin ${plugin} cannot call host method ${method}`);
}
