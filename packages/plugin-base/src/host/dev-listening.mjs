import { Context } from "cordis";
import { pluginId } from "./clients.mjs";
import { eventKey } from "./services.mjs";

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

export function listeningIn({ services, activities = null }, plugin) {
  const counts = new Map();
  for (const [service, entries] of services.listening) {
    for (const { ctx, event } of entries) {
      if (pluginId(ctx) !== plugin) continue;
      const key = `${service} ${event}`;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }
  const found = [...counts].map(([key, count]) => ({ service: key.split(" ")[0], event: key.split(" ")[1], count })).sort((a, b) => `${a.service} ${a.event}`.localeCompare(`${b.service} ${b.event}`));
  return { services: found, activities: activities?.listeners?.get(plugin)?.size ?? 0 };
}

export function emitTo(services, plugin, { service, event, data }) {
  services.root.emit({ [Context.filter]: (ctx) => pluginId(ctx) === plugin }, eventKey(service, event), data ?? null);
}

export function readListening(answer) {
  const services = (Array.isArray(answer?.services) ? answer.services : []).filter(
    (entry) => isObject(entry) && typeof entry.service === "string" && typeof entry.event === "string" && Number.isInteger(entry.count) && entry.count > 0,
  );
  return { services, activities: Number.isInteger(answer?.activities) && answer.activities > 0 ? answer.activities : 0 };
}

export function answerDevRequest(host, kind, params) {
  if (kind === "dev.listening") return listeningIn({ services: host.serviceHub, activities: host.pluginActivities }, params.plugin);
  emitTo(host.serviceHub, params.plugin, params);
  return true;
}
