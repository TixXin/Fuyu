import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { WebSocketServer } from "ws";
import { CLOSE, PEER_ORIGIN, WINDOW_PROTOCOL } from "../protocol.mjs";
import { attachDevStack } from "./dev-stack.mjs";
import { connectionSubscribed, subscriberId } from "./service-interest.mjs";
import { sameToken, WindowTokens } from "./window-tokens.mjs";

export { subscriberId };

export function connectedSubscribers(clients) {
  return [...new Set([...clients].filter((client) => client.socket.readyState === 1).map((client) => subscriberId(client.window, client.plugin)))];
}

const MAX_MESSAGE_BYTES = 16 * 1024 * 1024;
const CLOSE_GRACE_MS = 1000;
const WINDOW_TOKEN_IDLE_MS = 60_000;

const isOpenWindow = (client) => client.plugin === undefined && !client.peer && client.socket.readyState === 1;

function send(socket, message) {
  if (socket.readyState === 1) socket.send(JSON.stringify(message));
}

function failure(error, withStack = false) {
  const data = attachDevStack(error?.data, error, withStack);
  return { code: error?.code ?? "failed", message: String(error?.message ?? error), ...(data === undefined ? {} : { data }) };
}

export async function openWindowSocket({ origins, snapshot, onCall, onPeerClose = null, onSubscriberClose = null, helloWithinMs = 10000, windowTokenIdleMs = WINDOW_TOKEN_IDLE_MS, host = "127.0.0.1", includeStack = false }) {
  const token = randomBytes(32).toString("hex");
  const pluginTokens = new Map();
  const tokensByPlugin = new Map();
  const peerTokens = new Map();
  const windowTokens = new WindowTokens();
  const peerTokensByScope = new Map();
  const allowed = new Set([...origins, PEER_ORIGIN]);
  const server = new WebSocketServer({
    host,
    port: 0,
    maxPayload: MAX_MESSAGE_BYTES,
    verifyClient: ({ origin }, accept) => (allowed.has(origin) ? accept(true) : accept(false, 403, "origin not allowed")),
  });
  await once(server, "listening");
  const clients = new Set();
  const peerConnected = (plugin = null) =>
    [...clients].some((client) => client.peer && client.socket.readyState === 1 && (plugin === null || client.peerScope === null || client.peerScope === plugin));

  function resolvePluginToken(given) {
    if (typeof given !== "string") return null;
    for (const [candidate, plugin] of pluginTokens) {
      if (sameToken(given, candidate)) return plugin;
    }
    return null;
  }

  function resolvePeerToken(given) {
    if (typeof given !== "string") return null;
    for (const [candidate, scope] of peerTokens) {
      if (sameToken(given, candidate)) return { scope };
    }
    return null;
  }

  function snapshotFor(client, pushed = false) {
    if (client.peer) return { peer: true, ...(client.peerScope ? { plugin: client.peerScope } : {}) };
    return typeof snapshot === "function" ? snapshot({ window: client.window, plugin: client.plugin, ...(client.shell ? { shell: true, windowId: client.windowId, pushed } : {}) }) : snapshot;
  }

  function dropIdleWindow(group) {
    setTimeout(() => {
      if (![...clients].some((client) => client.group === group)) windowTokens.revoke((binding) => binding.group === group);
    }, windowTokenIdleMs).unref();
  }

  server.on("connection", (socket) => {
    let client = null;
    const timer = setTimeout(() => socket.close(CLOSE.noHello, "no hello in time"), helloWithinMs);
    socket.on("close", () => {
      clearTimeout(timer);
      const removed = client;
      if (removed) {
        clients.delete(removed);
        if (removed.group) dropIdleWindow(removed.group);
        const id = subscriberId(removed.window, removed.plugin);
        if (!connectedSubscribers(clients).includes(id)) onSubscriberClose?.(id);
      }
      if (removed?.peer && !peerConnected(removed.peerScope)) onPeerClose?.(removed.peerScope);
    });
    socket.on("message", async (data, binary) => {
      if (binary) return socket.close(1003, "text only");
      let message;
      try {
        message = JSON.parse(String(data));
      } catch {
        return socket.close(1007, "not JSON");
      }
      if (!client) {
        if (message?.type !== "hello") return socket.close(CLOSE.noHello, "say hello first");
        const isMain = sameToken(message.token, token);
        const resolvedPeer = isMain ? null : resolvePeerToken(message.token);
        const peer = Boolean(resolvedPeer);
        const bound = isMain || peer ? null : windowTokens.resolve(message.token);
        const plugin = isMain || peer ? undefined : bound ? bound.plugin : resolvePluginToken(message.token);
        if (!isMain && !peer && !bound && !plugin) return socket.close(CLOSE.badToken, "wrong token");
        if (message.protocol !== WINDOW_PROTOCOL) return socket.close(CLOSE.badProtocol, `protocol ${WINDOW_PROTOCOL} only`);
        if (bound && message.window !== bound.window) return socket.close(CLOSE.badToken, `this token only opens ${bound.window}`);
        clearTimeout(timer);
        const window = bound?.window ?? (typeof message.window === "string" ? message.window : "");
        const surface = !bound && typeof message.surface === "string" && message.surface ? message.surface : window;
        client = { socket, window, surface, plugin, peer, peerScope: resolvedPeer?.scope ?? null, shell: bound?.shell ?? false, windowId: bound?.windowId ?? null, group: bound?.group ?? null, seq: 0 };
        clients.add(client);
        send(socket, { type: "welcome", protocol: WINDOW_PROTOCOL, seq: client.seq, snapshot: snapshotFor(client) });
        return;
      }
      if (message?.type === "snapshot") {
        send(socket, { type: "snapshot", seq: client.seq, snapshot: snapshotFor(client) });
      } else if (message?.type === "call") {
        try {
          const progress = (data) => {
            try {
              send(socket, { type: "progress", id: message.id, data: data ?? null });
            } catch {}
          };
          const peerInfo = client.peer ? { scope: client.peerScope } : false;
          const result = await onCall(message.method, message.params, client.window, client.plugin, peerInfo, progress, client.shell);
          send(socket, { type: "result", id: message.id, result: result ?? null });
        } catch (error) {
          const withStack = typeof includeStack === "function" ? Boolean(includeStack(client.plugin)) : Boolean(includeStack);
          send(socket, { type: "result", id: message.id, error: failure(error, withStack) });
        }
      }
    });
  });

  return {
    port: server.address().port,
    token,
    resolvePeerToken,
    issuePluginToken(plugin) {
      if (typeof plugin !== "string" || !plugin) throw new TypeError("issuePluginToken requires a plugin id");
      const existing = tokensByPlugin.get(plugin);
      if (existing) return existing;
      const issued = randomBytes(32).toString("hex");
      tokensByPlugin.set(plugin, issued);
      pluginTokens.set(issued, plugin);
      return issued;
    },
    issueWindowToken(binding) {
      const issued = windowTokens.issue(binding);
      dropIdleWindow(windowTokens.resolve(issued).group);
      return issued;
    },
    refreshShells() {
      for (const client of clients) {
        if (client.shell) send(client.socket, { type: "snapshot", seq: client.seq, snapshot: snapshotFor(client, true) });
      }
    },
    issuePeerToken(plugin = null) {
      const scope = typeof plugin === "string" && plugin ? plugin : null;
      const previous = peerTokensByScope.get(scope);
      if (previous) peerTokens.delete(previous);
      const issued = randomBytes(32).toString("hex");
      peerTokensByScope.set(scope, issued);
      peerTokens.set(issued, scope);
      for (const client of [...clients]) {
        if (client.peer && client.peerScope === scope) client.socket.close(CLOSE.badToken, "a new peer token was issued");
      }
      return issued;
    },
    revokePeerToken(plugin = null) {
      const scope = typeof plugin === "string" && plugin ? plugin : null;
      const existing = peerTokensByScope.get(scope);
      if (!existing) return false;
      peerTokensByScope.delete(scope);
      peerTokens.delete(existing);
      for (const client of [...clients]) {
        if (client.peer && client.peerScope === scope) client.socket.close(CLOSE.badToken, "peer token revoked");
      }
      return true;
    },
    peerConnected,
    revokePluginToken(plugin) {
      const existing = tokensByPlugin.get(plugin);
      const windowed = windowTokens.revoke((binding) => binding.plugin === plugin && !binding.shell);
      if (!existing && !windowed) return false;
      tokensByPlugin.delete(plugin);
      pluginTokens.delete(existing);
      for (const client of [...clients]) {
        if (client.plugin === plugin && !client.shell) client.socket.close(CLOSE.badToken, "plugin token revoked");
      }
      return true;
    },
    revokeShells(matches) {
      const groups = windowTokens.shellGroups(matches);
      if (groups.size === 0) return;
      windowTokens.revoke(({ group }) => groups.has(group));
      for (const client of [...clients]) {
        if (groups.has(client.group)) client.socket.close(CLOSE.badToken, "the plugin of this window is off");
      }
    },
    publish(name, data, options = {}) {
      const privilegedOnly = options.privilegedOnly === true;
      const peerOnly = options.peer === true;
      const peerPlugin = typeof options.peerPlugin === "string" && options.peerPlugin ? options.peerPlugin : null;
      const targetPlugin = typeof options.plugin === "string" ? options.plugin : null;
      for (const client of clients) {
        if (client.socket.readyState !== 1) continue;
        if (peerOnly !== Boolean(client.peer) && (peerOnly || privilegedOnly || targetPlugin)) continue;
        if (peerOnly && peerPlugin && client.peerScope !== null && client.peerScope !== peerPlugin) continue;
        if (!peerOnly && client.peer && data && typeof data === "object" && typeof data.plugin === "string" && data.plugin && client.peerScope !== null && client.peerScope !== data.plugin) continue;
        if (privilegedOnly && client.plugin !== undefined) continue;
        if (!connectionSubscribed(options.subscribers, client)) continue;
        if (targetPlugin && client.plugin !== undefined && client.plugin !== targetPlugin) continue;
        client.seq += 1;
        client.socket.send(JSON.stringify({ type: "event", seq: client.seq, name, data }));
      }
    },
    windows: () => [...clients].filter(isOpenWindow).map((client) => client.surface),
    hasWindow(surface) {
      for (const client of clients) {
        if (isOpenWindow(client) && client.surface === surface) return true;
      }
      return false;
    },
    subscribers: () => connectedSubscribers(clients),
    async close() {
      for (const client of clients) client.socket.close(CLOSE.stopping, "the host is stopping");
      const late = setTimeout(() => {
        for (const socket of server.clients) socket.terminate();
      }, CLOSE_GRACE_MS);
      await new Promise((resolve) => server.close(() => resolve()));
      clearTimeout(late);
    },
  };
}
