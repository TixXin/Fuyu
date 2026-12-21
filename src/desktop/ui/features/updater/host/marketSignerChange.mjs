import { isKeyEndorsedBy } from "./marketStore.mjs";

export function installedSigner(installed, manualSignatures) {
  if (!installed) return null;
  if (installed.source === "market") return { role: "market", keyId: null };
  if (installed.source !== "manual") return null;
  const saved = manualSignatures?.[installed.id];
  if (!saved || saved.version !== installed.version) return null;
  if (saved.status === "verified-market") return { role: "market", keyId: saved.keyId ?? null };
  if (saved.status === "verified-author" && saved.keyId) return { role: "author", keyId: saved.keyId };
  return null;
}

export function signerChanged(previous, signature, { id, doc = null } = {}) {
  if (!previous) return false;
  if (signature?.status === "verified-market") return false;
  if (signature?.status !== "verified-author" || !signature.keyId) return true;
  if (previous.role !== "author" || previous.keyId === signature.keyId) return false;
  const authorKeys = doc?.plugins?.find((item) => item?.name === id)?.authorKeys ?? [];
  return !isKeyEndorsedBy(id, signature.keyId, authorKeys, previous.keyId);
}

export function fileSignerChanged({ installed, manualSignatures, signature, id, doc }) {
  return signerChanged(installedSigner(installed, manualSignatures), signature, { id, doc });
}

export function pickPluginForgets(options) {
  const pick = (name) => (typeof options?.[name] === "function" ? options[name] : null);
  return { secrets: pick("forgetSecrets"), approval: pick("forgetApprovalGrant"), system: pick("forgetSystemGrant") };
}

export async function forgetPluginGrants(forgets, id, { secrets = true } = {}) {
  const calls = [secrets ? forgets?.secrets : null, forgets?.approval, forgets?.system].filter(Boolean);
  for (const call of calls) await Promise.resolve().then(() => call(id)).catch(() => undefined);
}
