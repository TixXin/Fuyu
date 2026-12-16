import { networkInterfaces } from "node:os";
import { isPrivateIpv4 } from "../discovery.mjs";
import { broadcastIpv4, MAX_WAKE_TARGETS, normalizeMac } from "../wake.mjs";
import { isTailscaleAddress } from "./directServer.mjs";

const SKIP_NAME = /^(?:lo|docker|br-|veth|vmnet|vboxnet|utun|awdl|llw|bridge|virbr)/i;

function ipv4Entries(interfaces) {
  const out = [];
  for (const [name, entries] of Object.entries(interfaces)) {
    for (const entry of entries ?? []) {
      if (entry.internal || entry.family !== "IPv4" && entry.family !== 4) continue;
      out.push({ name, address: entry.address, netmask: entry.netmask, mac: entry.mac });
    }
  }
  return out;
}

export function lanAddresses(interfaces = networkInterfaces()) {
  const lan = ipv4Entries(interfaces).filter(({ name, address }) => !isTailscaleAddress(address) && !SKIP_NAME.test(name) && isPrivateIpv4(address));
  return [...new Set(lan.map((entry) => entry.address))].slice(0, 4);
}

export function wakeTargets(interfaces = networkInterfaces()) {
  const seen = new Set();
  const out = [];
  for (const { name, address, netmask, mac } of ipv4Entries(interfaces)) {
    if (isTailscaleAddress(address) || SKIP_NAME.test(name) || !isPrivateIpv4(address)) continue;
    const normalizedMac = normalizeMac(mac);
    const broadcast = broadcastIpv4(address, netmask);
    if (!normalizedMac || !broadcast) continue;
    const key = `${normalizedMac}|${broadcast}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ mac: normalizedMac, broadcast });
    if (out.length >= MAX_WAKE_TARGETS) break;
  }
  return out;
}

export function localEndpoints(port, interfaces = networkInterfaces()) {
  const tailscale = ipv4Entries(interfaces).filter(({ address }) => isTailscaleAddress(address)).map(({ address }) => `ws://${address}:${port}/ws`);
  return { lan: lanAddresses(interfaces).map((address) => `ws://${address}:${port}/ws`), tailscale: [...new Set(tailscale)].slice(0, 2) };
}
