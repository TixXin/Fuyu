import { closeSync, existsSync, fsyncSync, mkdirSync, openSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createIdentity, loadIdentity, randomBytes, toBase64Url, type Identity, type PairedDevice } from "../../../../../packages/mobile-client/src/index.mjs";
import { hostedAvailable } from "../../../../../packages/mobile-client/src/hostedRelay.mjs";
import { DEFAULT_CONFIG, LEGACY_DEFAULT_FLAGS, normalizeConfig, type BridgeConfig } from "./model.ts";
import { readRegistration } from "./pushRecord.ts";

export const CONFIG_FILE = "config.json";
export const BOOK_FILE = "devices.json";
export const SECRET_IDENTITY = "identity";
export const SECRET_ACCESS_CODE = "relayAccessCode";

export interface DeviceBook {
  desktopId: string;
  room: string;
  devices: PairedDevice[];
}

export interface SecretStore {
  get(params: { name: string }): Promise<{ value: string | null }>;
  set(params: { name: string; value: string }): Promise<unknown>;
  remove(params: { name: string }): Promise<unknown>;
}

function readJson(dir: string, file: string): unknown {
  const path = join(dir, file);
  if (!existsSync(path)) return null;
  try {
    return JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return null;
  }
}

function writeJson(dir: string, file: string, value: unknown): void {
  mkdirSync(dir, { recursive: true });
  const path = join(dir, file);
  const handle = openSync(`${path}.tmp`, "w");
  try {
    writeFileSync(handle, `${JSON.stringify(value, null, 2)}\n`, "utf8");
    fsyncSync(handle);
  } finally {
    closeSync(handle);
  }
  renameSync(`${path}.tmp`, path);
}

export const CONFIG_VERSION = 2;
const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;

const OLD_DEFAULTS: BridgeConfig = { ...DEFAULT_CONFIG, ...LEGACY_DEFAULT_FLAGS };

export function readConfig(dir: string): BridgeConfig {
  if (!existsSync(join(dir, CONFIG_FILE))) return normalizeConfig(null, DEFAULT_CONFIG);
  const stored = readJson(dir, CONFIG_FILE);
  if (!stored || typeof stored !== "object" || Array.isArray(stored)) return normalizeConfig(null, OLD_DEFAULTS);
  const record = stored as Record<string, unknown>;
  const version = typeof record.configVersion === "number" ? record.configVersion : 0;
  const base = version > 0 ? DEFAULT_CONFIG : OLD_DEFAULTS;
  const url = record.pushGatewayUrl;
  const withPush = "pushMode" in record ? record : { ...record, pushMode: typeof url === "string" && url.trim() !== "" ? "custom" : hostedAvailable() ? "off" : "custom" };
  const input = version >= CONFIG_VERSION ? withPush : { ...withPush, discoverable: false };
  const config = normalizeConfig(input, base);
  if (version < CONFIG_VERSION) {
    try {
      writeConfig(dir, config);
    } catch {
      return config;
    }
  }
  return config;
}

export function writeConfig(dir: string, config: BridgeConfig): void {
  writeJson(dir, CONFIG_FILE, { configVersion: CONFIG_VERSION, ...config });
}

function newId(prefix: string, bytes: number): string {
  return `${prefix}${toBase64Url(randomBytes(bytes))}`;
}

function isDevice(value: unknown): value is PairedDevice {
  const device = value as PairedDevice;
  return Boolean(device) && typeof device.id === "string" && typeof device.publicKey === "string" && typeof device.name === "string"
    && Number.isFinite(device.pairedAt) && Number.isFinite(device.lastSeenAt);
}

function cleanLabel(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() !== "" ? value.trim().slice(0, 64) : undefined;
}

function withDeviceExtras(device: PairedDevice): PairedDevice {
  const { push, pairedName, previousName, renamedAt, ...rest } = device;
  const registration = readRegistration(push);
  const cleanPaired = cleanLabel(pairedName);
  const cleanPrev = cleanLabel(previousName);
  const cleanRenamedAt = typeof renamedAt === "number" && Number.isFinite(renamedAt) ? renamedAt : undefined;
  return {
    id: rest.id,
    name: rest.name,
    publicKey: rest.publicKey,
    pairedAt: rest.pairedAt,
    lastSeenAt: rest.lastSeenAt,
    ...(cleanPaired ? { pairedName: cleanPaired } : {}),
    ...(cleanPrev ? { previousName: cleanPrev } : {}),
    ...(cleanRenamedAt !== undefined ? { renamedAt: cleanRenamedAt } : {}),
    ...(registration ? { push: registration } : {}),
  };
}

export class BookError extends Error {
  readonly code: "BOOK_UNREADABLE" | "BOOK_DAMAGED";

  constructor(code: "BOOK_UNREADABLE" | "BOOK_DAMAGED", message: string) {
    super(message);
    this.code = code;
  }
}

function parseBook(raw: string): Partial<DeviceBook> {
  let stored: Partial<DeviceBook> | null;
  try {
    stored = JSON.parse(raw);
  } catch (error) {
    throw new BookError("BOOK_DAMAGED", (error as Error).message);
  }
  if (typeof stored?.desktopId !== "string" || !ID_PATTERN.test(stored.desktopId) || !Array.isArray(stored.devices)) {
    throw new BookError("BOOK_DAMAGED", `${BOOK_FILE} has no computer id or no list of phones`);
  }
  return stored;
}

export function storedBook(dir: string): DeviceBook | null {
  let raw: string;
  try {
    raw = readFileSync(join(dir, BOOK_FILE), "utf8");
  } catch (error) {
    if ((error as { code?: string }).code === "ENOENT") return null;
    throw new BookError("BOOK_UNREADABLE", (error as Error).message);
  }
  const stored = parseBook(raw);
  const book: DeviceBook = {
    desktopId: stored.desktopId as string,
    room: typeof stored.room === "string" && ID_PATTERN.test(stored.room) ? stored.room : newId("room-", 18),
    devices: (stored.devices as unknown[]).filter(isDevice).slice(0, 16).map(withDeviceExtras),
  };
  if (stored.room !== book.room) writeBook(dir, book);
  return book;
}

export function readBook(dir: string): DeviceBook {
  const stored = storedBook(dir);
  if (stored) return stored;
  const book: DeviceBook = { desktopId: newId("desk-", 12), room: newId("room-", 18), devices: [] };
  writeBook(dir, book);
  return book;
}

export function writeBook(dir: string, book: DeviceBook): void {
  writeJson(dir, BOOK_FILE, {
    desktopId: book.desktopId,
    room: book.room,
    devices: book.devices.map(({ id, name, publicKey, pairedAt, lastSeenAt, pairedName, previousName, renamedAt, push }) => ({
      id,
      name,
      publicKey,
      pairedAt,
      lastSeenAt,
      ...(pairedName ? { pairedName } : {}),
      ...(previousName ? { previousName } : {}),
      ...(typeof renamedAt === "number" && Number.isFinite(renamedAt) ? { renamedAt } : {}),
      ...(push ? { push } : {}),
    })),
  });
}

export async function ensureIdentity(secrets: SecretStore): Promise<Identity> {
  const { value } = await secrets.get({ name: SECRET_IDENTITY });
  if (value) {
    try {
      return await loadIdentity(JSON.parse(value));
    } catch {
      await secrets.remove({ name: SECRET_IDENTITY });
    }
  }
  const identity = await createIdentity();
  await secrets.set({ name: SECRET_IDENTITY, value: JSON.stringify({ publicKey: identity.publicKey, privateJwk: identity.privateJwk }) });
  return identity;
}
