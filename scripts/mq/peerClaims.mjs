import { claimText } from "../tasks/taskFile.mjs";
import { claimsHere, peerTasks, savePeerClaims } from "../tasks/taskPeers.mjs";
import { askFollow, configuredPeer } from "./peerLink.mjs";

const SWAP_MS = 20_000;
const taken = (fields) => fields.status === "进行中" && fields.owner;

export function tell(root, peer, request = {}) {
  const answer = askFollow(peer, { ...request, claims: claimsHere(root) });
  if (answer.claims) {
    peer.swapped = true;
    savePeerClaims(root, answer.claims);
    peer.undone = answer.undone ?? [];
  }
  return answer;
}

export function claimClashes(root) {
  const theirs = new Map(peerTasks(root).filter(({ fields }) => taken(fields)).map(({ fields }) => [fields.id, fields]));
  return claimsHere(root).filter((mine) => taken(mine) && theirs.has(mine.id)).map((mine) => `${mine.id}：本机 ${claimText(mine)}，对方 ${claimText(theirs.get(mine.id))}`);
}

export function swapClaims(root, warn = console.warn) {
  const peer = configuredPeer(root);
  if (!peer || peer.error) return false;
  try {
    if (tell(root, { ...peer, until: Date.now() + SWAP_MS }).claims) return true;
    warn("连不上另一台机器，没核对它最新的认领和编号，按上次同步的放行；连上后撞了会报出来");
  } catch (error) {
    warn(`没和另一台机器核对认领和编号：${error.message.split("\n")[0]}`);
  }
  return false;
}

export function warnClashes(root, ids, warn = console.warn) {
  for (const clash of claimClashes(root).filter((line) => ids.some((id) => line.startsWith(`${id}：`)))) warn(`两台机器都认领了 ${clash}。先商量由谁做，另一个跑 pnpm tasks release`);
}
