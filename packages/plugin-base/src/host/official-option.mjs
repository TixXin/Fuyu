import { SOURCE } from "./sources-key.mjs";

export function restrictedEntry(options) {
  if (options === null || typeof options !== "object") return false;
  if (options.trusted === true) return false;
  if (options.source === "manual") return options.verified !== true;
  if (options.source === "market") return options.unreviewed === true;
  return false;
}

export function isVerifiedOfficialOption(options) {
  if (options === null || typeof options !== "object" || restrictedEntry(options)) return false;
  const meta = options[SOURCE];
  if (meta?.rejected) return false;
  const source = meta?.source ?? options.source;
  const verifiedSource = (source === "market" && options.unreviewed !== true) || (source === "manual" && options.verified === true);
  if (!verifiedSource) return false;
  const id = typeof options.id === "string" ? options.id : typeof meta?.package === "string" ? meta.package : "";
  if (!id.startsWith("@fuyu/")) return false;
  if (meta) return meta.official === true && (typeof meta.package !== "string" || meta.package === id);
  return options.official === true;
}
