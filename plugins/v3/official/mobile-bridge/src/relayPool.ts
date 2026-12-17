import { connectDesktopRelay, type DesktopGateway, type GatewaySession, type RelayStatus } from "../../../../../packages/mobile-client/src/index.mjs";
import type { Schedule } from "./pushQueue.ts";
import { newProvedRoom, type RoomController } from "./roomState.ts";

const RETIRE_REJOIN_DELAY_MS = 120;
const RETIRE_DRAIN_MS = 180;
const PAIR_READY_WAIT_MS = 300;
const MAX_TIMER_MS = 2_147_483_600;

export interface RelayPool {
  sync(): void;
  onSessionsChanged(sessions: GatewaySession[]): void;
  openPairingRoom(): Promise<string>;
  closePairingRoom(): void;
  stop(): void;
}
type RelayConn = ReturnType<typeof connectDesktopRelay>;
interface RetiringHandle { conn: RelayConn | null; stopJoin: (() => unknown) | null; stopExpiry: (() => unknown) | null }

export function createRelayPool(options: {
  gateway: DesktopGateway;
  rooms: RoomController;
  url: string;
  desktopId: string;
  officialMode: boolean;
  accessCode?: string;
  schedule: Schedule;
  onStatus(status: RelayStatus): void;
  now?: () => number;
}): RelayPool {
  const now = options.now ?? (() => Date.now());
  let stopped = false;
  let activeRoom: string | null = null;
  let activeConn: RelayConn | null = null;
  const retiringConns = new Map<string, RetiringHandle>();
  const drainingConns = new Map<string, { conn: RelayConn; stopDrain: () => unknown }>();
  let pairingEntry: { room: string; conn: RelayConn } | null = null;
  let pairingOpening = 0;
  let pairingSeq = 0;
  const cancelTimer = (stopFn: (() => unknown) | null | undefined) => {
    if (!stopFn) return;
    try {
      void Promise.resolve(stopFn()).catch(() => undefined);
    } catch {
      return;
    }
  };
  const closePairingRoom = () => {
    if (!pairingEntry) return;
    const current = pairingEntry;
    pairingEntry = null;
    current.conn.close();
  };
  const openRetireConn = (room: string, secret?: string): RelayConn =>
    connectDesktopRelay({
      gateway: options.gateway,
      url: options.url,
      room,
      roomSecret: secret,
      linkId: `relay:retire:${room}`,
      desktopId: options.desktopId,
      accessCode: options.accessCode,
      now,
    });
  const sync = () => {
    if (stopped) return;
    options.rooms.pruneExpired();
    const desiredActive = options.rooms.active();
    let vacatedRoom: string | null = null;
    if (activeRoom !== desiredActive.room) {
      const prevConn = activeConn;
      vacatedRoom = prevConn ? activeRoom : null;
      const roomName = desiredActive.room;
      activeRoom = roomName;
      const draining = drainingConns.get(roomName);
      if (draining) {
        drainingConns.delete(roomName);
        cancelTimer(draining.stopDrain);
        draining.conn.close();
      }
      activeConn = connectDesktopRelay({
        gateway: options.gateway,
        url: options.url,
        room: roomName,
        roomSecret: desiredActive.secret,
        linkId: `relay:active:${roomName}`,
        desktopId: options.desktopId,
        accessCode: options.accessCode,
        now,
        onStatus: (status) => {
          if (!stopped && activeRoom === roomName) options.onStatus(status);
        },
      });
      prevConn?.close();
    }
    const desiredRetiring = new Map(
      options.rooms.retiring().filter((entry) => !options.officialMode || Boolean(entry.secret)).map((entry) => [entry.room, entry]),
    );
    const liveSessions = options.gateway.activeSessions();
    for (const [room, handle] of [...retiringConns.entries()]) {
      if (desiredRetiring.has(room)) continue;
      retiringConns.delete(room);
      cancelTimer(handle.stopJoin);
      cancelTimer(handle.stopExpiry);
      if (!handle.conn) continue;
      const linkId = `relay:retire:${room}`;
      if (!liveSessions.some((session) => session.link.id === linkId)) {
        handle.conn.close();
        continue;
      }
      const conn = handle.conn;
      const stopDrain = options.schedule(() => {
        drainingConns.delete(room);
        conn.close();
      }, RETIRE_DRAIN_MS);
      drainingConns.set(room, { conn, stopDrain });
    }
    for (const [room, entry] of desiredRetiring.entries()) {
      if (retiringConns.has(room)) continue;
      const draining = drainingConns.get(room);
      if (draining) {
        drainingConns.delete(room);
        cancelTimer(draining.stopDrain);
        draining.conn.close();
      }
      const ttl = Math.min(Math.max(1, entry.expiresAt - now()), MAX_TIMER_MS);
      const handle: RetiringHandle = { conn: null, stopJoin: null, stopExpiry: options.schedule(() => sync(), ttl) };
      if (room === vacatedRoom) {
        handle.stopJoin = options.schedule(() => {
          handle.stopJoin = null;
          if (!stopped && retiringConns.get(room) === handle) handle.conn = openRetireConn(room, entry.secret);
        }, RETIRE_REJOIN_DELAY_MS);
      } else {
        handle.conn = openRetireConn(room, entry.secret);
      }
      retiringConns.set(room, handle);
    }
  };
  async function openPairingRoomNow(): Promise<string> {
    const { room, secret } = await newProvedRoom();
    if (stopped) return room;
    let settled = false;
    let finish = () => {};
    const ready = new Promise<void>((resolve) => {
      finish = () => {
        if (settled) return;
        settled = true;
        resolve();
      };
    });
    const stopWait = options.schedule(() => finish(), PAIR_READY_WAIT_MS);
    const conn = connectDesktopRelay({
      gateway: options.gateway,
      url: options.url,
      room,
      roomSecret: secret,
      linkId: `relay:pair:${room}`,
      desktopId: options.desktopId,
      accessCode: options.accessCode,
      now,
      onStatus: (status) => {
        if (status.state === "online" || status.state === "error" || status.state === "stopped") finish();
      },
    });
    pairingEntry = { room, conn };
    await ready;
    cancelTimer(stopWait);
    return room;
  }
  sync();
  return {
    sync,
    onSessionsChanged(sessions) {
      if (stopped) return;
      if (options.rooms.confirm(sessions)) sync();
      if (pairingEntry && pairingOpening === 0 && !options.gateway.hasPendingPairingTokens()) {
        const pairLinkId = `relay:pair:${pairingEntry.room}`;
        if (!options.gateway.hasHelloInFlight(pairLinkId) && !sessions.some((session) => session.link.id === pairLinkId)) closePairingRoom();
      }
    },
    async openPairingRoom() {
      closePairingRoom();
      const attempt = ++pairingSeq;
      pairingOpening = attempt;
      const room = await openPairingRoomNow().finally(() => {
        if (pairingOpening === attempt) pairingOpening = 0;
      });
      return room;
    },
    closePairingRoom,
    stop() {
      stopped = true;
      closePairingRoom();
      activeConn?.close();
      activeConn = null;
      for (const handle of retiringConns.values()) {
        cancelTimer(handle.stopJoin);
        cancelTimer(handle.stopExpiry);
        handle.conn?.close();
      }
      retiringConns.clear();
      for (const handle of drainingConns.values()) {
        cancelTimer(handle.stopDrain);
        handle.conn.close();
      }
      drainingConns.clear();
    },
  };
}
