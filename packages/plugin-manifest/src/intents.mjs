export const SEMANTIC_PAYLOAD_TYPES = Object.freeze([
  "text/plain",
  "text/markdown",
  "url",
  "file",
  "files",
  "image",
  "json",
]);

export const MAX_COMMAND_PAYLOAD_TYPES = 8;
export const JSON_SUBTYPE_PATTERN = /^json\/[a-z][a-z0-9._-]{0,63}$/;
export const SEMANTIC_PAYLOAD_PATTERN = "^(?:text/plain|text/markdown|url|file|files|image|json|json/[a-z][a-z0-9._-]{0,63})$";

const BASE_SET = new Set(SEMANTIC_PAYLOAD_TYPES);

export function isSemanticPayloadType(value) {
  if (typeof value !== "string") return false;
  return BASE_SET.has(value) || JSON_SUBTYPE_PATTERN.test(value);
}

export function payloadBaseType(type) {
  if (typeof type !== "string") return null;
  if (BASE_SET.has(type)) return type;
  if (JSON_SUBTYPE_PATTERN.test(type)) return "json";
  return null;
}

export function semanticPayloadMatches(offered, accepted) {
  if (!isSemanticPayloadType(offered) || !isSemanticPayloadType(accepted)) return false;
  if (offered === accepted) return true;
  if (accepted === "json" && JSON_SUBTYPE_PATTERN.test(offered)) return true;
  if (accepted === "text/plain" && (offered === "text/markdown" || offered === "url")) return true;
  if (accepted === "files" && offered === "file") return true;
  return false;
}

export function semanticPayloadCompatible(offered, acceptedList) {
  if (!Array.isArray(acceptedList) || acceptedList.length === 0) return false;
  return acceptedList.some((accepted) => semanticPayloadMatches(offered, accepted));
}
