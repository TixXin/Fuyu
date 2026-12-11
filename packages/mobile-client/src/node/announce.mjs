import { createSocket } from "node:dgram";
import { lanAddresses } from "./endpoints.mjs";
import { answersFor, encodeResponse, MDNS_GROUP, MDNS_PORT, parseMessage, serviceRecords, withTtl } from "./mdns.mjs";

export const DISCOVERY_PROTOCOL = "1";
const LEGACY_TTL = 10;
const REJOIN_MS = 30_000;
const ANNOUNCE_DELAYS_MS = [0, 1000, 3000];

function label(text, max) {
  return String(text).replace(/[^A-Za-z0-9_-]/g, "").slice(0, max) || "fuyu";
}

export function discoveryTxt({ desktopId, name, publicKey }) {
  const clean = String(name ?? "").replace(/[\u0000-\u001f]/g, "").slice(0, 64);
  return [`v=${DISCOVERY_PROTOCOL}`, `id=${desktopId}`, `n=${clean}`, `pk=${publicKey}`];
}

export function startAnnouncer({ desktopId, name, publicKey, port, addresses = () => lanAddresses(), mdnsPort = MDNS_PORT, multicast = true, onError = () => {} }) {
  const instance = label(desktopId, 40);
  const host = `fuyu-${label(desktopId, 12)}.local`;
  let currentName = name;
  const records = () => serviceRecords({ instance, host, port, txt: discoveryTxt({ desktopId, name: currentName, publicKey }), addresses: addresses() });
  const all = (set) => [set.ptr, set.srv, set.txt, ...set.a];
  const socket = createSocket({ type: "udp4", reuseAddr: true });
  const joined = new Set();
  const timers = new Set();
  let closed = false;

  const send = (packet, address = MDNS_GROUP, toPort = mdnsPort) => {
    if (closed) return;
    socket.send(packet, toPort, address, (error) => {
      if (error) onError(error);
    });
  };

  const announce = () => {
    const set = records();
    if (!set.a.length) return;
    send(encodeResponse({ answers: all(set) }));
  };

  const join = () => {
    if (!multicast || closed) return;
    for (const address of addresses()) {
      if (joined.has(address)) continue;
      try {
        socket.addMembership(MDNS_GROUP, address);
        joined.add(address);
      } catch (error) {
        onError(error);
      }
    }
  };

  socket.on("error", (error) => onError(error));
  socket.on("message", (packet, from) => {
    let message;
    try {
      message = parseMessage(packet);
    } catch {
      return;
    }
    if (message.response || !message.questions.length) return;
    const reply = answersFor(message.questions, records());
    if (!reply) return;
    if (from.port !== MDNS_PORT) {
      const legacy = { id: message.id, questions: message.questions, answers: withTtl(reply.answers, LEGACY_TTL), additionals: withTtl(reply.additionals, LEGACY_TTL) };
      send(encodeResponse(legacy), from.address, from.port);
      return;
    }
    send(encodeResponse(reply));
  });

  const ready = new Promise((resolve, reject) => {
    socket.once("error", reject);
    socket.bind(mdnsPort, () => {
      socket.off("error", reject);
      if (multicast) {
        socket.setMulticastTTL(255);
        socket.setMulticastLoopback(true);
        join();
        for (const delay of ANNOUNCE_DELAYS_MS) {
          const timer = setTimeout(() => {
            timers.delete(timer);
            announce();
          }, delay);
          timers.add(timer);
        }
      }
      resolve(socket.address().port);
    });
  });

  const rejoin = setInterval(join, REJOIN_MS);
  rejoin.unref?.();

  return {
    ready,
    rename(next) {
      if (next === currentName) return;
      currentName = next;
      if (multicast) announce();
    },
    close() {
      if (closed) return Promise.resolve();
      clearInterval(rejoin);
      for (const timer of timers) clearTimeout(timer);
      return new Promise((resolve) => {
        const finish = () => {
          closed = true;
          try {
            socket.close(() => resolve());
          } catch {
            resolve();
          }
        };
        const set = records();
        if (!multicast || !set.a.length) return finish();
        socket.send(encodeResponse({ answers: withTtl(all(set), 0) }), mdnsPort, MDNS_GROUP, finish);
        return undefined;
      });
    },
  };
}
