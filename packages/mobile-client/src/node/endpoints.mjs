import { networkInterfaces } from "node:os";
import { isTailscaleAddress } from "./directServer.mjs";

const SKIP_NAME = /^(?:lo|docker|br-|veth|vmnet|vboxnet|utun|awdl|llw|bridge|virbr)/i;

function isPrivateV4(address) {
  const [a, b] = address.split(".").map(Number);
  return a === 10 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168);
}

function ipv4Entries(interfaces) {
  const out = [];
  for (const [name, entries] of Object.entries(interfaces)) {
    for (const entry of entries ?? []) {
      if (entry.internal || entry.family !== "IPv4" && entry.family !== 4) continue;
      out.push({ name, address: entry.address });
    }
  }
  return out;
}

export function lanAddresses(interfaces = networkInterfaces()) {
  const lan = ipv4Entries(interfaces).filter(({ name, address }) => !isTailscaleAddress(address) && !SKIP_NAME.test(name) && isPrivateV4(address));
  return [...new Set(lan.map((entry) => entry.address))].slice(0, 4);
}

export function localEndpoints(port, interfaces = networkInterfaces()) {
  const tailscale = ipv4Entries(interfaces).filter(({ address }) => isTailscaleAddress(address)).map(({ address }) => `ws://${address}:${port}/ws`);
  return { lan: lanAddresses(interfaces).map((address) => `ws://${address}:${port}/ws`), tailscale: [...new Set(tailscale)].slice(0, 2) };
}
