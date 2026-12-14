import { createRoomSecret, deriveRoomId, isProvedRoomId, type GatewaySession } from "../../../../../packages/mobile-client/src/index.mjs";
import type { DeviceBook, SecretStore } from "./store.ts";

export const SECRET_ROOMS = "relayRooms";
export const RETIRING_ROOM_TTL_MS = 30 * 24 * 60 * 60 * 1000;
export const MAX_RETIRING_ROOMS = 16;
const SAVE_RETRY_MS = [0, 300, 1500];
const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;

export interface RoomCredential { room: string; secret?: string }
export interface RetiringRoom extends RoomCredential { expiresAt: number; pendingDeviceIds: string[]; minSeq?: number }
export interface RelayRoomState { active: RoomCredential; retiring: RetiringRoom[] }
export interface RoomController {
  active(): RoomCredential;
  retiring(): RetiringRoom[];
  rotate(remainingDeviceIds: string[], minSeq?: number | (() => number)): Promise<RoomCredential>;
  confirm(sessions: GatewaySession[]): boolean;
  pruneExpired(): boolean;
}

async function validProvedCredential(candidate: unknown): Promise<RoomCredential | null> {
  if (!candidate || typeof candidate !== "object") return null;
  const { room, secret } = candidate as { room?: unknown; secret?: unknown };
  if (typeof room !== "string" || typeof secret !== "string" || !ID_PATTERN.test(room)) return null;
  try {
    return (await deriveRoomId(secret)) === room ? { room, secret } : null;
  } catch {
    return null;
  }
}

export async function newProvedRoom(): Promise<Required<RoomCredential>> {
  const secret = await createRoomSecret();
  return { room: await deriveRoomId(secret), secret };
}

function serialize(state: RelayRoomState): string {
  return JSON.stringify({
    active: state.active,
    retiring: state.retiring.map(({ room, secret, expiresAt, pendingDeviceIds }) => ({ room, ...(secret ? { secret } : {}), expiresAt, pendingDeviceIds })),
  });
}

function afterRotation(state: RelayRoomState, active: RoomCredential, remaining: string[], ts: number, minSeq: number | undefined, greetedMeanwhile: boolean): RelayRoomState {
  if (remaining.length === 0) return { active, retiring: [] };
  const previous = state.active;
  const carried = state.retiring
    .filter((entry) => entry.expiresAt > ts && entry.room !== previous.room && entry.room !== active.room)
    .map((entry) => ({
      ...entry,
      pendingDeviceIds: entry.pendingDeviceIds.filter((id) => remaining.includes(id)),
      ...(greetedMeanwhile && minSeq !== undefined ? { minSeq } : {}),
    }))
    .filter((entry) => entry.pendingDeviceIds.length > 0);
  const knowPrevious = greetedMeanwhile ? remaining : remaining.filter((id) => !carried.some((entry) => entry.pendingDeviceIds.includes(id)));
  const head: RetiringRoom = {
    room: previous.room,
    ...(previous.secret ? { secret: previous.secret } : {}),
    expiresAt: ts + RETIRING_ROOM_TTL_MS,
    pendingDeviceIds: knowPrevious,
    ...(minSeq !== undefined ? { minSeq } : {}),
  };
  return { active, retiring: (knowPrevious.length > 0 ? [head, ...carried] : carried).slice(0, MAX_RETIRING_ROOMS) };
}

export async function ensureRoomController(options: {
  secrets: SecretStore;
  book: DeviceBook;
  saveBook(): void;
  now?: () => number;
  wait: (ms: number) => Promise<unknown>;
  warn?: (message: string) => void;
}): Promise<RoomController> {
  const now = options.now ?? (() => Date.now());
  const { secrets, book, saveBook, wait } = options;
  let dirty = false;
  let parsed: Partial<RelayRoomState> | null = null;
  const stored = (await secrets.get({ name: SECRET_ROOMS })).value;
  if (stored) {
    try {
      const value = JSON.parse(stored);
      if (value && typeof value === "object" && !Array.isArray(value)) parsed = value as Partial<RelayRoomState>;
    } catch {
      dirty = true;
    }
  }
  let active = await validProvedCredential(parsed?.active);
  const rawRetiring: unknown[] = Array.isArray(parsed?.retiring) ? [...parsed.retiring] : [];
  const created = !active;
  if (!active) {
    active = await newProvedRoom();
    dirty = true;
    if (book.devices.length > 0 && ID_PATTERN.test(book.room) && book.room !== active.room && !isProvedRoomId(book.room)) {
      rawRetiring.unshift({ room: book.room, expiresAt: now() + RETIRING_ROOM_TTL_MS, pendingDeviceIds: book.devices.map((device) => device.id) });
    }
  }
  const knownIds = new Set(book.devices.map((device) => device.id));
  const currentNow = now();
  const retiring: RetiringRoom[] = [];
  for (const item of rawRetiring) {
    if (!item || typeof item !== "object") {
      dirty = true;
      continue;
    }
    const entry = item as Partial<RetiringRoom>;
    if (typeof entry.room !== "string" || !ID_PATTERN.test(entry.room) || entry.room === active.room || typeof entry.expiresAt !== "number" || !Number.isFinite(entry.expiresAt) || entry.expiresAt <= currentNow) {
      dirty = true;
      continue;
    }
    let secret: string | undefined;
    if (entry.secret !== undefined) {
      const verified = await validProvedCredential({ room: entry.room, secret: entry.secret });
      if (!verified) {
        dirty = true;
        continue;
      }
      secret = verified.secret;
    }
    const rawPending = Array.isArray(entry.pendingDeviceIds) ? entry.pendingDeviceIds.filter((id): id is string => typeof id === "string") : [];
    const pendingDeviceIds = [...new Set(rawPending.filter((id) => knownIds.has(id)))];
    if (pendingDeviceIds.length !== rawPending.length) dirty = true;
    if (pendingDeviceIds.length === 0 || retiring.some((existing) => existing.room === entry.room)) {
      dirty = true;
      continue;
    }
    retiring.push({
      room: entry.room,
      ...(secret ? { secret } : {}),
      expiresAt: entry.expiresAt,
      pendingDeviceIds,
    });
  }
  if (retiring.length > MAX_RETIRING_ROOMS) {
    retiring.length = MAX_RETIRING_ROOMS;
    dirty = true;
  }
  let state: RelayRoomState = { active, retiring };
  let savedRoom: string | null = null;
  let writeChain: Promise<void> = Promise.resolve();
  const write = (next: RelayRoomState): Promise<void> => {
    const done = writeChain.then(async () => {
      await secrets.set({ name: SECRET_ROOMS, value: serialize(next) });
      savedRoom = next.active.room;
    });
    writeChain = done.catch(() => undefined);
    return done;
  };
  const persist = () => void write(state).catch(() => undefined);
  const syncBook = () => {
    if (book.room === state.active.room) return;
    book.room = state.active.room;
    saveBook();
  };
  const writeWithRetry = async (build: () => RelayRoomState): Promise<RelayRoomState> => {
    for (let attempt = 0; ; attempt += 1) {
      const next = build();
      try {
        await write(next);
        return next;
      } catch (error) {
        const delay = SAVE_RETRY_MS[attempt];
        if (delay === undefined) throw error;
        await wait(delay);
      }
    }
  };
  if (created) {
    try {
      await writeWithRetry(() => state);
    } catch (error) {
      if (!ID_PATTERN.test(book.room) || isProvedRoomId(book.room)) throw error;
      state = { active: { room: book.room }, retiring: retiring.filter((entry) => entry.room !== book.room) };
      options.warn?.(`relay room not upgraded, could not save it (${(error as Error)?.message ?? String(error)})`);
    }
  } else if (dirty) {
    persist();
    await writeChain;
  }
  syncBook();
  let rotateChain: Promise<RoomCredential> = Promise.resolve(state.active);
  const pruneExpired = (): boolean => {
    const ts = now();
    const filtered = state.retiring.filter((entry) => entry.expiresAt > ts && entry.pendingDeviceIds.length > 0);
    if (filtered.length === state.retiring.length) return false;
    state = { ...state, retiring: filtered };
    persist();
    return true;
  };
  return {
    active: () => state.active,
    retiring: () => state.retiring,
    pruneExpired,
    confirm(sessions) {
      const ts = now();
      let changed = false;
      const nextRetiring: RetiringRoom[] = [];
      for (const entry of state.retiring) {
        if (entry.expiresAt <= ts) {
          changed = true;
          continue;
        }
        const minSeq = entry.minSeq ?? 0;
        const confirmed = new Set<string>();
        for (const session of sessions) {
          if (session.verified && (session.seq ?? 0) > minSeq) confirmed.add(session.deviceId);
        }
        const left = entry.pendingDeviceIds.filter((id) => !confirmed.has(id));
        if (left.length !== entry.pendingDeviceIds.length) changed = true;
        if (left.length > 0) nextRetiring.push({ ...entry, pendingDeviceIds: left });
        else changed = true;
      }
      if (changed) {
        state = { ...state, retiring: nextRetiring };
        persist();
      }
      return changed;
    },
    rotate(remainingDeviceIds, minSeq) {
      const seqNow = () => (typeof minSeq === "function" ? minSeq() : minSeq);
      const seqAtStart = seqNow();
      const remaining = [...new Set(remainingDeviceIds)];
      const run = rotateChain.then(async () => {
        const nextActive = await newProvedRoom();
        for (;;) {
          let base = state;
          let seq = seqAtStart;
          try {
            const next = await writeWithRetry(() => {
              base = state;
              seq = seqNow();
              return afterRotation(base, nextActive, remaining, now(), seq, seq !== seqAtStart);
            });
            if (state !== base || seqNow() !== seq) continue;
            state = next;
          } catch (error) {
            await writeChain;
            if (savedRoom !== nextActive.room) {
              options.warn?.(`relay room not changed, could not save the new one (${(error as Error)?.message ?? String(error)})`);
              return state.active;
            }
            state = afterRotation(state, nextActive, remaining, now(), seqNow(), seqNow() !== seqAtStart);
          }
          syncBook();
          return state.active;
        }
      });
      rotateChain = run.catch(() => state.active);
      return run;
    },
  };
}
