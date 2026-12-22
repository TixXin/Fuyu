import { PEER_WINDOW, SERVICE_NAME } from "../protocol.mjs";
import { MEMBER_NAME } from "../services.mjs";
import { attachDevStack, jsonOrUndefined } from "./dev-stack.mjs";
import { fiberEntry } from "./owner.mjs";

const PEER_PREFIX = `${PEER_WINDOW}\0`;

export function handleWindowSubscription({ method, params, window, plugin, allowed, interest, getProvider, onChanged }) {
  if (method === "service.on" && typeof params?.service === "string" && (plugin || window)) {
    allowed?.({ plugin, window, event: params.event }, params.service);
  }
  if (!params || typeof params !== "object") throw serviceError("bad-params", `${method} needs { service, event }`);
  checkServiceName(params.service);
  if (typeof params.event !== "string" || !MEMBER_NAME.test(params.event)) {
    throw serviceError("bad-params", `${method} needs the name of an event`);
  }
  const key = `service:${params.service}:${params.event}`;
  const subscriber = subscriberId(window, plugin);
  if (method === "service.off") {
    const wanted = interest.get(key);
    wanted?.delete(subscriber);
    if (wanted && !wanted.size) interest.delete(key);
    onChanged(params.service);
    return true;
  }
  const provider = getProvider(params.service);
  if (provider && !(typeof params.event === "string" && Object.hasOwn(provider.definition.events, params.event))) {
    throw serviceError("no-event", `${params.service} declares no event ${params.event}`);
  }
  if (!interest.has(key)) interest.set(key, new Set());
  interest.get(key).add(subscriber);
  onChanged(params.service);
  return true;
}

export function serviceError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function wrapServiceFailure(error, withStack = false) {
  const hasCode = typeof error?.code === "string" && error.code;
  const data = attachDevStack(hasCode ? jsonOrUndefined(error.data) : undefined, error, withStack);
  return serviceError(hasCode ? error.code : "failed", String(error?.message ?? error), data);
}

export function checkServiceName(name) {
  if (typeof name !== "string" || !SERVICE_NAME.test(name)) {
    throw serviceError("bad-params", `${String(name)} is not a service name like "timers/v1"`);
  }
}

export function checkServiceDefinition(definition) {
  const ok = definition && typeof definition === "object" && definition.methods && typeof definition.methods === "object" && definition.events && typeof definition.events === "object";
  if (!ok) throw new TypeError("a service needs a definition from defineService()");
  checkServiceName(definition.name);
}

export function undeclaredServiceEvent(provider, event) {
  const name = provider.definition.name;
  return serviceError("no-event", `the provider of ${name} (${provider.plugin}) declares no event ${String(event)}, so this listener would never run`, { service: name, event: String(event), provider: provider.plugin });
}

export function entryOptionsOfCtx(ctx) {
  for (let fiber = ctx.fiber; fiber; ) {
    const entry = fiberEntry(fiber);
    if (entry) return entry.options ?? {};
    const parent = fiber.parent?.fiber;
    if (!parent || parent === fiber) break;
    fiber = parent;
  }
  return null;
}

export function subscriberId(window, plugin) {
  return typeof plugin === "string" && plugin ? `${window}\0${plugin}` : window;
}

export function interestIn(listening, interest, name, extraEvents = []) {
  const events = new Set([...(listening.get(name) ?? [])].map(({ event }) => event));
  for (const ev of extraEvents) if (typeof ev === "string" && ev) events.add(ev);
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

export function clearWindowInterest(interest, internalPeers, onChanged) {
  const keep = new Set([...(internalPeers ?? [])].flatMap((p) => p.connected()));
  const touched = new Set();
  for (const [key, wanted] of [...interest.entries()]) {
    for (const sub of [...wanted]) {
      if (!keep.has(sub)) {
        wanted.delete(sub);
        touched.add(key.split(":")[1]);
      }
    }
    if (!wanted.size) interest.delete(key);
  }
  touched.forEach((name) => onChanged(name));
}

export function anySubscribed(subscribers, window, plugins) {
  if (!(subscribers instanceof Set)) return true;
  for (const plugin of plugins) if (subscribers.has(subscriberId(window, plugin))) return true;
  return false;
}

export function connectionSubscribed(subscribers, client) {
  if (!(subscribers instanceof Set) || (!client.peer && client.plugin === undefined)) return true;
  if (!client.peer) return subscribers.has(subscriberId(client.window, client.plugin));
  if (client.peerScope !== null) return subscribers.has(subscriberId(PEER_WINDOW, client.peerScope));
  return [...subscribers].some((id) => id.startsWith(PEER_PREFIX));
}

export function publishToSubscribers(interest, windows, internalPeers, key, name, event, data, onChanged, plugin = null) {
  const wanted = interest.get(key);
  if (!wanted || (!windows && !internalPeers?.size)) return;
  const connected = new Set([
    ...(windows ? windows.connected() : []),
    ...[...(internalPeers ?? [])].flatMap((p) => p.connected()),
  ]);
  const live = (id) => connected.has(id) || (id.startsWith(PEER_PREFIX) && connected.has(PEER_WINDOW));
  for (const subscriber of [...wanted]) if (!live(subscriber)) wanted.delete(subscriber);
  if (!wanted.size) {
    interest.delete(key);
    return void onChanged(name);
  }
  const message = { service: name, event, data: data ?? null };
  const send = (ev, msg, opts) => {
    windows?.publish(ev, msg, opts);
    for (const p of internalPeers ?? []) p.publish(ev, msg, opts);
  };
  if (plugin === null) return void send("service", message, { subscribers: new Set(wanted) });
  send("service", message, { plugin });
  if (wanted.has(subscriberId(PEER_WINDOW, plugin))) send("service", { ...message, plugin }, { peer: true });
}
