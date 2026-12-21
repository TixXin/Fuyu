export const SOURCE = Symbol.for("fuyu.plugin-source");
export const TIER = Symbol.for("fuyu.plugin-tier");

function isRestrictedOption(options) {
  if (options === null || typeof options !== "object") return false;
  if (options.trusted === true) return false;
  if (options.source === "manual") return options.verified !== true;
  if (options.source === "market") return options.unreviewed === true;
  return false;
}

function isFoundationPackageId(id) {
  return typeof id === "string" && id.startsWith("@fuyu/base-");
}

export function isVerifiedOfficialOption(options) {
  if (options === null || typeof options !== "object" || isRestrictedOption(options)) return false;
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

export function layerOfOptions(options) {
  if (options?.kind === "essential") return "essential";
  if (options?.kind === "builtin") return options.layer === "foundation" ? "foundation" : "official";
  if (isVerifiedOfficialOption(options)) {
    const id = typeof options.id === "string" ? options.id : options[SOURCE]?.package;
    return isFoundationPackageId(id) || options[SOURCE]?.layer === "foundation" ? "foundation" : "official";
  }
  return "third-party";
}

export function isFoundationLayer(options) {
  const layer = layerOfOptions(options);
  return layer === "essential" || layer === "foundation";
}

export function isHostDevMode() {
  return process.argv.includes("--dev") || process.execArgv.includes("--enable-source-maps");
}

export function trustedGatewayEntry(entry, devHost = isHostDevMode()) {
  const options = entry?.options;
  if (!options || options[TIER] === "restricted") return false;
  const source = options[SOURCE]?.source;
  if (source === "builtin") return true;
  if (source === "dev") return devHost === true;
  return isVerifiedOfficialOption(options);
}
