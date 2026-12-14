const REDACTED = "[REDACTED]";

const SECRET_KEY_PARTS = [
  "API_KEY",
  "APIKEY",
  "SECRET",
  "TOKEN",
  "PASSWORD",
  "PASSWD",
  "PRIVATE_KEY",
  "ACCESS_KEY",
  "AUTHORIZATION",
  "AUTH_HEADER",
  "COOKIE",
  "CREDENTIAL",
];

function isSecretIdent(name: string): boolean {
  const upper = name.toUpperCase();
  return SECRET_KEY_PARTS.some((part) => upper.includes(part));
}

const PEM_BLOCK = /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|$)/g;
const URL_USERINFO = /([a-z][a-z0-9+.-]*:\/\/)([^/\s?#"')<>@]+)@(?=[A-Za-z0-9[\].-])/gi;
const URL_QUERY_SECRET = /([?&;])(access_token|auth_token|id_token|refresh_token|api_key|apikey|token|secret|password|passwd|client_secret|private_key|access_key|sig|signature|x-amz-signature|x-amz-security-token|x-goog-signature|sas|key)=([^&#;"'\s)\],>]+)/gi;
const AUTH_HEADER = /\b((?:Proxy-)?Authorization|X-API-Key|X-Auth-Token|Set-Cookie|Cookie)(\s*:\s*)(?:(Bearer|Basic|Token|Digest)\s+)?([^\r\n"'`,;}\]]+)/gi;
const AUTH_SCHEME = /\b(Bearer|Basic)\s+(?!\[REDACTED\])([A-Za-z0-9._~+/=-]{8,})/gi;
const CURL_USER_FLAG = /(^|\s)(-u|--user)(\s+)("[^"\n]*"|'[^'\n]*'|[^\s,;)'"]+)/g;
const CLI_SECRET_FLAG = /(--(?:[A-Za-z0-9-]+-)?(?:token|api-key|apikey|password|passwd|secret|access-key|private-key|client-secret))(\s+)("[^"\n]*"|'[^'\n]*'|[^\s,;)'"]+)/gi;
const ENV_ASSIGN = /\b([A-Za-z_][A-Za-z0-9_-]*)=("[^"\n]*"|'[^'\n]*'|[^\s,;)\\\]]+)/g;
const JSON_FIELD = /(["'])([A-Za-z0-9_.-]+)\1(\s*:\s*)(["'])([^"'\n]*)\4/g;

const TOKEN_PATTERNS: RegExp[] = [
  /\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b/g,
  /\bsk-(?:ant|proj|live|test)-[A-Za-z0-9._-]{12,}\b/g,
  /\brk-(?:live|test)-[A-Za-z0-9._-]{12,}\b/g,
  /\bsk-[A-Za-z0-9._-]{16,}\b/g,
  /\bgh[pousr]_[A-Za-z0-9_]{16,}\b/g,
  /\bgithub_pat_[A-Za-z0-9_]{16,}\b/g,
  /\bglpat-[A-Za-z0-9._-]{12,}\b/g,
  /\bnpm_[A-Za-z0-9]{16,}\b/g,
  /\bpypi-[A-Za-z0-9_-]{20,}\b/g,
  /\bAIza[0-9A-Za-z_-]{20,}\b/g,
  /\bxox[baprs]-[A-Za-z0-9-]{12,}\b/g,
  /\b(?:AKIA|ASIA)[0-9A-Z]{12,20}\b/g,
];

function maskQuotedOrRaw(raw: string): string {
  if ((raw.startsWith('"') && raw.endsWith('"')) || (raw.startsWith("'") && raw.endsWith("'"))) {
    return `${raw[0]}${REDACTED}${raw[0]}`;
  }
  return REDACTED;
}

export function redactPushText(input: string): string {
  if (!input) return input;
  let out = input.replace(PEM_BLOCK, REDACTED);
  out = out.replace(URL_USERINFO, `$1${REDACTED}@`);
  out = out.replace(URL_QUERY_SECRET, (_m, sep: string, key: string) => `${sep}${key}=${REDACTED}`);
  out = out.replace(AUTH_HEADER, (_m, header: string, colon: string, scheme: string | undefined) =>
    scheme ? `${header}${colon}${scheme} ${REDACTED}` : `${header}${colon}${REDACTED}`,
  );
  out = out.replace(AUTH_SCHEME, (_m, scheme: string) => `${scheme} ${REDACTED}`);
  out = out.replace(CURL_USER_FLAG, (_m, lead: string, flag: string, sp: string, val: string) => `${lead}${flag}${sp}${maskQuotedOrRaw(val)}`);
  out = out.replace(CLI_SECRET_FLAG, (_m, flag: string, sp: string, val: string) => `${flag}${sp}${maskQuotedOrRaw(val)}`);
  out = out.replace(ENV_ASSIGN, (full, key: string, val: string) => (isSecretIdent(key) ? `${key}=${maskQuotedOrRaw(val)}` : full));
  out = out.replace(JSON_FIELD, (full, q1: string, key: string, colon: string, q2: string) =>
    isSecretIdent(key) ? `${q1}${key}${q1}${colon}${q2}${REDACTED}${q2}` : full,
  );
  for (const pattern of TOKEN_PATTERNS) {
    out = out.replace(pattern, REDACTED);
  }
  return out;
}
