export const MAX_WAITING_PER_PLUGIN_SLOT = 16;
export const MAX_WAITING_PER_PLUGIN = 64;
export const MAX_WAITING_SLOTS_PER_PLUGIN = 16;
export const MAX_WAITING_TOTAL = 1024;
export const MAX_WAITING_SHARE = 0.125;

const positive = (value, fallback) => (Number.isInteger(value) && value >= 1 ? value : fallback);

export function waitingCaps(options = {}) {
  const total = positive(options.maxWaitingTotal, MAX_WAITING_TOTAL);
  const share = typeof options.maxWaitingShare === "number" && options.maxWaitingShare > 0 && options.maxWaitingShare <= 1 ? options.maxWaitingShare : MAX_WAITING_SHARE;
  return Object.freeze({
    perPluginSlot: positive(options.maxWaitingPerPluginSlot, MAX_WAITING_PER_PLUGIN_SLOT),
    perPlugin: Math.max(1, Math.min(positive(options.maxWaitingPerPlugin, MAX_WAITING_PER_PLUGIN), Math.floor(total * share))),
    slotsPerPlugin: positive(options.maxWaitingSlotsPerPlugin, MAX_WAITING_SLOTS_PER_PLUGIN),
    total,
  });
}

export function waitingLimitProblem(waiting, caps, name, owner) {
  let total = 0;
  let ownerTotal = 0;
  let ownerInSlot = 0;
  const ownerSlots = new Set();
  for (const [slot, list] of waiting) {
    for (const record of list) {
      if (record.disposed) continue;
      total += 1;
      if (record.owner !== owner) continue;
      ownerTotal += 1;
      ownerSlots.add(slot);
      if (slot === name) ownerInSlot += 1;
    }
  }
  if (ownerInSlot >= caps.perPluginSlot) return `${owner} reached the per-slot waiting limit ${caps.perPluginSlot} in ${name}`;
  if (ownerTotal >= caps.perPlugin) return `${owner} reached its waiting limit ${caps.perPlugin}`;
  if (!ownerSlots.has(name) && ownerSlots.size >= caps.slotsPerPlugin) return `${owner} already waits on ${caps.slotsPerPlugin} undefined slots (rejected ${name})`;
  if (total >= caps.total) return `the waiting room is full at ${caps.total} items (rejected ${owner} -> ${name})`;
  return null;
}
