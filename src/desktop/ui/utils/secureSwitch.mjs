import { isBlank, isPlainObject, keyWords, looksSecret } from "./pluginConfigKeys.mjs";

const STRONG = ["starttls", "tls", "ssl", "https", "insecure", "unsecure", "encryption", "encrypted", "encrypt", "unauthorized", "selfsigned", "plaintext", "cleartext"];
const CHECKS = ["secure", "security", "verification", "verify"];
const CERTS = ["certificates", "certificate", "certs", "cert"];
const PEERS = ["hostname", "host", "peer", "server", "connection"];
const DOING = ["skip", "ignore", "disabled", "disable", "bypass", "allow", "accept", "trust", "strict", "require", "no", "check", "validate", "validation", "reject", "without", "unverified", "invalid", "unsafe"];
const FILLERS = ["use", "enabled", "enable", "force", "is", "mode", "errors", "error"];
const SCHEMES = new Set(["protocol", "scheme", "transport"]);
const REVERSED = new Set(["insecure", "unsecure", "unsafe", "skip", "ignore", "disable", "disabled", "bypass", "no", "without", "unverified", "invalid", "selfsigned", "plaintext", "cleartext"]);
const LENIENT = new Set(["allow", "accept", "trust"]);
const LENIENT_ABOUT = new Set([...CERTS, "unauthorized", "http"]);
const JOINED = [...STRONG, ...CHECKS, ...CERTS, ...PEERS, ...DOING, ...FILLERS].join("|");
const COMPOUND = new RegExp(`^(?:${JOINED})+$`);
const COMPOUND_PARTS = new RegExp(JOINED, "g");
const SECURE_SCHEME = /^(?:https|wss|smtps|imaps|pop3s|ftps|sftp|mqtts|ldaps|tls|ssl)$/i;
const PLAIN_SCHEME = /^(?:http|ws|smtp|imap|pop3|ftp|mqtt|ldap|tcp|plain|plaintext)$/i;
const ON_WORD = /^(?:true|on|yes|1)$/i;
const OFF_WORD = /^(?:false|off|no|none|0|disabled?|never|insecure)$/i;
const SWITCH = /^(?:enabled?|on|active)$/i;
const PAIRS = { "self signed": "selfsigned", "plain text": "plaintext", "clear text": "cleartext", "check hostname": "verify", "match hostname": "verify" };
const ON = "true";
const OFF = "false";
const FLIPPED = { [ON]: OFF, [OFF]: ON };

function wordsOf(name) {
  const words = keyWords(name).flatMap((word) => (COMPOUND.test(word) ? word.match(COMPOUND_PARTS) : [word]));
  return [...words, ...words.slice(1).flatMap((word, at) => PAIRS[`${words[at]} ${word}`] ?? [])];
}

function namesGuard(words) {
  const has = (list) => words.some((word) => list.includes(word));
  if (has(STRONG)) return true;
  if (has(CERTS)) return has(CHECKS) || has(DOING);
  return has(CHECKS) && (has(PEERS) || words.every((word) => [CHECKS, DOING, FILLERS].some((list) => list.includes(word))));
}

function sideOf(name, inside) {
  const words = wordsOf(name);
  const has = (list) => words.some((word) => list.has(word));
  const lenient = has(LENIENT) && has(LENIENT_ABOUT);
  if (!inside && !lenient && !namesGuard(words)) return has(SCHEMES) ? "scheme" : null;
  return lenient || has(REVERSED) ? "reversed" : "guard";
}

function plainState(value) {
  if (isBlank(value)) return null;
  if (isPlainObject(value)) {
    const [, inner] = Object.entries(value).find(([key]) => SWITCH.test(key)) ?? [];
    return inner === undefined || isPlainObject(inner) ? ON : plainState(inner);
  }
  if (Array.isArray(value)) return value.some(isPlainObject) ? ON : JSON.stringify(value);
  const text = String(value).trim();
  if (ON_WORD.test(text) || SECURE_SCHEME.test(text)) return ON;
  return OFF_WORD.test(text) || PLAIN_SCHEME.test(text) ? OFF : text;
}

function isWeaker(name, next, current, inside) {
  const side = sideOf(name, inside);
  if (side === null) return SECURE_SCHEME.test(String(current)) && PLAIN_SCHEME.test(String(next));
  const read = (value) => {
    const state = plainState(value);
    return side === "reversed" ? (FLIPPED[state] ?? state) : state;
  };
  const after = read(next);
  const before = read(current);
  return after !== before && after !== ON && before !== OFF && (side !== "scheme" || before === ON || after === OFF);
}

function mentions(value) {
  if (Array.isArray(value)) return value.some(mentions);
  if (!isPlainObject(value)) return typeof value === "string" && SECURE_SCHEME.test(value);
  return Object.entries(value).some(([key, inner]) => mentions(inner) || (!looksSecret(key) && sideOf(key, false) !== null));
}

const shownValue = (value) => (isBlank(value) ? "" : typeof value === "object" ? plainState(value) : String(value));

export function weakened(next, current, sameItem) {
  const inObject = (after, before, path, inside) =>
    Object.keys({ ...before, ...after }).filter((key) => !looksSecret(key)).flatMap((key) => {
      if (inside && SWITCH.test(key)) return [];
      const at = path === "" ? key : `${path}.${key}`;
      const found = isWeaker(key, after[key], before[key], inside) ? [{ key: at, value: shownValue(after[key]), current: isBlank(before[key]) ? null : shownValue(before[key]) }] : [];
      return [...found, ...inValue(after[key], before[key], at, inside || ["guard", "reversed"].includes(sideOf(key, false)))];
    });
  const inList = (after, before, path, inside) => {
    const items = after.filter(isPlainObject);
    const left = before.filter(isPlainObject);
    const take = (item, choices) => {
      const ranked = choices
        .map((other) => ({ other, found: inObject(item, other, path, inside), equal: JSON.stringify(item) === JSON.stringify(other) }))
        .sort((a, b) => a.found.length - b.found.length || Number(b.equal) - Number(a.equal));
      if (ranked.length === 0) return null;
      left.splice(left.indexOf(ranked[0].other), 1);
      return ranked[0].found;
    };
    const matched = items.map((item) => take(item, left.filter((other) => sameItem(item, other))));
    return items.flatMap((item, at) => matched[at] ?? take(item, left) ?? inObject(item, {}, path, inside));
  };
  const inValue = (after, before, path, inside) => {
    if (!inside && !mentions(after) && !mentions(before)) return [];
    if (Array.isArray(after)) return inList(after, Array.isArray(before) ? before : [], path, inside);
    return isPlainObject(after) ? inObject(after, isPlainObject(before) ? before : {}, path, inside) : [];
  };
  return Object.keys(next).flatMap((field) => inObject({ [field]: next[field] }, { [field]: current[field] }, "", false).map((row) => ({ ...row, field })));
}
