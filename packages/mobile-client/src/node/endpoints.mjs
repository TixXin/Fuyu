import { networkInterfaces } from "node:os";
import { isTailscaleAddress } from "./directServer.mjs";

const SKIP_NAME = /^(?:lo|docker|br-|veth|vmnet|vboxnet|utun|awdl|llw|bridge|virbr)/i;

function isPrivateV4(address) {
  const [a, b] = address.split(".").map(Number);
  return a === 10 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168);
}

export function localEndpoints(port, interfaces = networkInterfaces()) {
  const lan = [];
  const tailscale = [];
  for (const [name, entries] of Object.entries(interfaces)) {
    for (const entry of entries ?? []) {
      if (entry.internal || entry.family !== "IPv4" && entry.family !== 4) continue;
      const url = `ws://${entry.address}:${port}/ws`;
      if (isTailscaleAddress(entry.address)) tailscale.push(url);
      else if (!SKIP_NAME.test(name) && isPrivateV4(entry.address)) lan.push(url);
    }
  }
  return { lan: [...new Set(lan)].slice(0, 4), tailscale: [...new Set(tailscale)].slice(0, 2) };
}
