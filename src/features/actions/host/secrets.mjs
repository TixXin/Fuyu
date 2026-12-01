import { createHash } from "node:crypto";

export function secretKey(actionId, name) {
  return `${createHash("sha256").update(actionId).digest("hex").slice(0, 12)}.${name}`;
}

export function createActionSecrets(client) {
  const stored = async () => new Set((await client.list({}))?.names ?? []);
  return {
    async missing(actionId, names) {
      if (names.length === 0) return [];
      const have = await stored();
      return names.filter((name) => !have.has(secretKey(actionId, name)));
    },
    async values(actionId, names) {
      const values = {};
      const missing = [];
      for (const name of names) {
        const answer = await client.get({ name: secretKey(actionId, name) }).catch(() => null);
        if (typeof answer?.value === "string" && answer.value !== "") values[name] = answer.value;
        else missing.push(name);
      }
      return { values, missing };
    },
    set: (actionId, name, value) => client.set({ name: secretKey(actionId, name), value }),
    remove: (actionId, name) => client.remove({ name: secretKey(actionId, name) }),
    async clear(actionId, names) {
      for (const name of names) await client.remove({ name: secretKey(actionId, name) }).catch(() => undefined);
    },
  };
}
