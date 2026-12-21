import { isPrivateIpv4 } from "./discovery.mjs";

export const MAX_WAKE_TARGETS = 4;

const MAC_PATTERN = /^([0-9A-Fa-f]{2})([:-])([0-9A-Fa-f]{2})(?:\2([0-9A-Fa-f]{2})){4}$/;
const IPV4_PATTERN = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;
const ZERO_MAC = "00:00:00:00:00:00";
const BROADCAST_MAC = "FF:FF:FF:FF:FF:FF";

function parseIpv4(address) {
  const match = IPV4_PATTERN.exec(String(address ?? ""));
  if (!match) return null;
  const parts = match.slice(1).map(Number);
  if (parts.some((part) => part > 255)) return null;
  return (((parts[0] << 24) | (parts[1] << 16) | (parts[2] << 8) | parts[3]) >>> 0);
}

function formatIpv4(value) {
  return `${(value >>> 24) & 255}.${(value >>> 16) & 255}.${(value >>> 8) & 255}.${value & 255}`;
}

export function normalizeMac(value) {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!MAC_PATTERN.test(trimmed)) return null;
  const normalized = trimmed.replace(/-/g, ":").toUpperCase();
  if (normalized === ZERO_MAC || normalized === BROADCAST_MAC) return null;
  return normalized;
}

export function isWakeBroadcast(value) {
  if (typeof value !== "string") return false;
  if (parseIpv4(value) === 0xffffffff) return true;
  return isPrivateIpv4(value);
}

export function broadcastIpv4(address, netmask) {
  if (!isPrivateIpv4(address)) return null;
  const ip = parseIpv4(address);
  const mask = parseIpv4(netmask);
  if (ip === null || mask === null || mask === 0) return null;
  const inverted = (~mask) >>> 0;
  if ((inverted & (inverted + 1)) !== 0) return null;
  const result = formatIpv4((ip | inverted) >>> 0);
  return isWakeBroadcast(result) ? result : null;
}

export function normalizeWakeTarget(value) {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const mac = normalizeMac(value.mac ?? value.m);
  const broadcast = typeof (value.broadcast ?? value.b) === "string" ? String(value.broadcast ?? value.b).trim() : "";
  if (!mac || !isWakeBroadcast(broadcast)) return null;
  return { mac, broadcast };
}

export function readWakeTargets(list) {
  if (!Array.isArray(list)) return [];
  const seen = new Set();
  const out = [];
  for (const item of list) {
    const normalized = normalizeWakeTarget(item);
    if (!normalized) continue;
    const key = `${normalized.mac}|${normalized.broadcast}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(normalized);
    if (out.length >= MAX_WAKE_TARGETS) break;
  }
  return out;
}

export function encodeWakeTargets(list) {
  return readWakeTargets(list).map(({ mac, broadcast }) => ({ m: mac, b: broadcast }));
}

export function decodeWakeTargets(list) {
  return readWakeTargets(list);
}

export function mergeWakeTargets(stored, welcome) {
  const fresh = readWakeTargets(welcome && typeof welcome === "object" ? welcome.wake : undefined);
  if (fresh.length > 0) return fresh;
  const kept = readWakeTargets(stored);
  return kept.length > 0 ? kept : undefined;
}

export const WAKE_PORT = 9;
export const MAGIC_PACKET_BYTES = 102;
const LIMITED_BROADCAST = "255.255.255.255";

export function buildMagicPacket(mac) {
  const normalized = normalizeMac(mac);
  if (!normalized) return null;
  const octets = normalized.split(":").map((hex) => Number.parseInt(hex, 16));
  const packet = new Uint8Array(MAGIC_PACKET_BYTES);
  packet.fill(0xff, 0, 6);
  for (let i = 0; i < 16; i += 1) {
    packet.set(octets, 6 + i * 6);
  }
  return packet;
}

export function planWakePackets(targets) {
  const cleaned = readWakeTargets(targets);
  if (!cleaned.length) return [];
  const seen = new Set();
  const plan = [];
  const push = (mac, broadcast) => {
    const key = `${mac}|${broadcast}`;
    if (seen.has(key)) return;
    seen.add(key);
    plan.push({ mac, broadcast, port: WAKE_PORT });
  };
  for (const target of cleaned) {
    push(target.mac, target.broadcast);
    if (target.broadcast !== LIMITED_BROADCAST) {
      push(target.mac, LIMITED_BROADCAST);
    }
  }
  return plan;
}
