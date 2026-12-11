import { PEER_WINDOW } from "../protocol.mjs";

const PEER_PREFIX = `${PEER_WINDOW}\0`;

export function subscriberId(window, plugin) {
  return typeof plugin === "string" && plugin ? `${window}\0${plugin}` : window;
}

export function interestIn(listening, interest, name) {
  const events = new Set([...(listening.get(name) ?? [])].map(({ event }) => event));
  const prefix = `service:${name}:`;
  for (const key of interest.keys()) if (key.startsWith(prefix)) events.add(key.slice(prefix.length));
  return [...events].sort();
}

export function watchProviderInterest(interestWatchers, isActive, currentEvents, provider, listener) {
  const name = provider.definition.name;
  if (!interestWatchers.has(name)) interestWatchers.set(name, new Set());
  const entry = { provider, listener, active: isActive(provider) };
  interestWatchers.get(name).add(entry);
  listener(entry.active ? currentEvents(name) : []);
  return () => interestWatchers.get(name)?.delete(entry);
}

export function notifyInterest(interestWatchers, isActive, currentEvents, name) {
  const watchers = interestWatchers.get(name);
  if (!watchers?.size) return;
  const events = currentEvents(name);
  for (const entry of [...watchers]) {
    const nowActive = isActive(entry.provider);
    if (nowActive) {
      entry.active = true;
      entry.listener(events);
    } else if (entry.active) {
      entry.active = false;
      entry.listener([]);
    }
  }
}

export function dropSubscriber(interest, subscriber, onChanged) {
  if (typeof subscriber !== "string" || !subscriber) return;
  const matches = (id) => id === subscriber || (subscriber === PEER_WINDOW && id.startsWith(PEER_PREFIX));
  const touched = new Set();
  for (const [key, wanted] of [...interest.entries()]) {
    const dropped = [...wanted].filter(matches);
    if (!dropped.length) continue;
    dropped.forEach((id) => wanted.delete(id));
    if (!wanted.size) interest.delete(key);
    touched.add(key.split(":")[1]);
  }
  touched.forEach((name) => onChanged(name));
}

export function clearAllInterest(interest, onChanged) {
  const names = new Set([...interest.keys()].map((key) => key.split(":")[1]));
  interest.clear();
  names.forEach((name) => onChanged(name));
}

export function publishToSubscribers(interest, windows, key, name, event, data, onChanged, plugin = null) {
  const wanted = interest.get(key);
  if (!wanted || !windows) return;
  const connected = new Set(windows.connected());
  const live = (id) => connected.has(id) || (id.startsWith(PEER_PREFIX) && connected.has(PEER_WINDOW));
  for (const subscriber of [...wanted]) if (!live(subscriber)) wanted.delete(subscriber);
  if (!wanted.size) {
    interest.delete(key);
    return void onChanged(name);
  }
  const message = { service: name, event, data: data ?? null };
  if (plugin === null) return void windows.publish("service", message);
  windows.publish("service", message, { plugin });
  if (wanted.has(subscriberId(PEER_WINDOW, plugin))) windows.publish("service", { ...message, plugin }, { peer: true });
}
