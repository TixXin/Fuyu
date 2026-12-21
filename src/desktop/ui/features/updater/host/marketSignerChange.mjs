import { isKeyEndorsedBy, marketError } from "./marketStore.mjs";

export function installedSigner(installed, { manualSignatures, trustedAuthors } = {}) {
  if (!installed) return null;
  if (installed.source === "market") return { role: "market", keyId: null, authorKeyId: trustedAuthors?.[installed.id]?.keyId ?? null };
  if (installed.source !== "manual") return null;
  const saved = manualSignatures?.[installed.id];
  if (!saved || saved.version !== installed.version) return null;
  if (saved.status === "verified-market") return { role: "market", keyId: saved.keyId ?? null, authorKeyId: null };
  if (saved.status === "verified-author" && saved.keyId) return { role: "author", keyId: saved.keyId, authorKeyId: saved.keyId };
  return null;
}

function sameBytesAsInstalled(installed, manualSignatures, sha256) {
  const saved = manualSignatures?.[installed.id];
  return typeof sha256 === "string" && saved?.version === installed.version && typeof saved.sha256 === "string" && saved.sha256 === sha256.toLowerCase();
}

export function fileSignerChanged({ installed, manualSignatures, trustedAuthors, signature, sha256, id, doc = null }) {
  if (!installed) return false;
  if (sameBytesAsInstalled(installed, manualSignatures, sha256)) return false;
  const previous = installedSigner(installed, { manualSignatures, trustedAuthors });
  if (!previous) return true;
  if (signature?.status === "verified-market") return previous.role !== "market";
  if (signature?.status !== "verified-author" || !signature.keyId) return true;
  const before = previous.authorKeyId;
  if (!before) return true;
  if (before === signature.keyId) return false;
  const authorKeys = doc?.plugins?.find((item) => item?.name === id)?.authorKeys ?? [];
  return !isKeyEndorsedBy(id, signature.keyId, authorKeys, before);
}

export function pickPluginForgets(options) {
  const pick = (name) => (typeof options?.[name] === "function" ? options[name] : null);
  return { secrets: pick("forgetSecrets"), approval: pick("forgetApprovalGrant"), system: pick("forgetSystemGrant") };
}

export async function forgetPluginGrants(forgets, id, { secrets = true, strict = false } = {}) {
  const calls = [secrets ? forgets?.secrets : null, forgets?.approval, forgets?.system].filter(Boolean);
  const failures = [];
  for (const call of calls) {
    await Promise.resolve().then(() => call(id)).catch((error) => failures.push(String(error?.message ?? error)));
  }
  if (strict && failures.length > 0) {
    throw marketError("grants-not-cleared", `Could not clear the earlier permissions of ${id}, so it was not replaced: ${failures.join("; ")}`);
  }
}
