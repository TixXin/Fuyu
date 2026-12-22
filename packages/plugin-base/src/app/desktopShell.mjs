import { forbidden, shellTask } from "../host/plugin-window-calls.mjs";
import { SERVICE_CALLS, SLOT_SURFACES } from "../protocol.mjs";

const DESKTOP_WINDOW = "desktop";

const WIDGET_SLOT = "island.widget/v1";
const WIDGET_WINDOWS = new Set([DESKTOP_WINDOW, "island"]);
const PLUGIN_METHODS = new Set(["settings.setup", "island.open", "island.openBuiltin", "island.collapse"]);
const WIDGET_SERVICES = new Map([
  ["actions/v1", { methods: ["run"], events: [] }],
  ["agents/v1", { methods: ["usage"], events: [] }],
  ["calendar/v1", { methods: ["events", "sources"], events: ["changed"] }],
  ["lyrics/v1", { methods: ["lookup"], events: ["changed"] }],
  ["media/v1", { methods: ["nowPlaying", "playPause"], events: [] }],
  ["reminders/v1", { methods: ["push"], events: [] }],
  ["timers/v1", { methods: ["list", "start", "pause", "resume", "extend", "remove", "dismissRinging", "adopt"], events: ["changed", "due"] }],
  ["todos/v1", { methods: ["list", "add"], events: ["changed"] }],
  ["translator/v1", { methods: ["translate"], events: [] }],
]);

export function desktopAllows(method, params) {
  if (method === "plugin.call") return params?.plugin === "desktop-widgets" && params.method === "syncSlotOwners";
  if (!SERVICE_CALLS.includes(method)) return false;
  const service = WIDGET_SERVICES.get(params?.service);
  if (!service) return false;
  return method === "service.call" ? service.methods.includes(params.method) : service.events.includes(params.event);
}

export function desktopView(host) {
  const points = host.slotPoints();
  const surfaceOf = (slot) => points[slot]?.surface ?? (Object.hasOwn(SLOT_SURFACES, slot) ? SLOT_SURFACES[slot] : null);
  const fits = ({ window = null, windows = [], slots, desktopWidgets }) =>
    window === DESKTOP_WINDOW || windows.includes(DESKTOP_WINDOW) || Boolean(desktopWidgets) || Boolean(slots?.some((slot) => slot === WIDGET_SLOT || surfaceOf(slot) === DESKTOP_WINDOW));
  const clients = host.clients().filter((entry) => WIDGET_WINDOWS.has(entry.window) && fits(entry));
  const dormantSlots = host.dormantSlots().filter(fits);
  const used = new Set([...clients, ...dormantSlots].flatMap(({ slots }) => slots ?? []));
  const slotPoints = Object.fromEntries(Object.entries(points).filter(([name, point]) => point.surface === DESKTOP_WINDOW || used.has(name)));
  const plugins = new Set([...clients, ...dormantSlots].map(({ plugin }) => plugin));
  return { clients, dormantSlots, slotPoints, plugins };
}

function desktopCall({ host, extensionCall, method, params, window, progress }) {
  const plugin = typeof params?.plugin === "string" ? params.plugin : "";
  const allowed = () => {
    if (!desktopView(host).plugins.has(plugin)) throw forbidden(`the desktop widgets window cannot call ${method} for ${plugin || "no plugin"}`);
  };
  const task = shellTask(host, method, params, window, plugin, allowed);
  if (task) return task.value;
  if (PLUGIN_METHODS.has(method)) {
    allowed();
    return extensionCall(method, params, window, plugin)?.value ?? null;
  }
  if (!desktopAllows(method, params)) throw forbidden(`the desktop widgets window cannot call ${[method, params?.service, params?.method ?? params?.event].filter(Boolean).join(" ")}`);
  if (method === "plugin.call") return host.ctx.clients.call(params.plugin, params.method, params.params, window);
  return host.serviceHub.windowCall(method, params, window, undefined, progress, true);
}

export const desktopShell = Object.freeze({ view: desktopView, call: desktopCall });
