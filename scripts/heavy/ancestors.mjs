import { execFileSync } from "node:child_process";
import { alive } from "./queue.mjs";

const processTable = () => execFileSync("ps", ["-A", "-o", "pid=,ppid="], { encoding: "utf8" });

export function ancestorPids(start = process.ppid, list = processTable) {
  let parents;
  try {
    parents = new Map(list().trim().split("\n").map((line) => line.trim().split(/\s+/).map(Number)));
  } catch {
    parents = new Map();
  }
  const chain = [];
  for (let pid = start; pid > 1 && !chain.includes(pid); pid = parents.get(pid)) chain.push(pid);
  return chain;
}

export function orphaned(watch, { parent = process.ppid, isAlive = alive } = {}) {
  return parent !== watch[0] || watch.some((pid) => !isAlive(pid));
}
