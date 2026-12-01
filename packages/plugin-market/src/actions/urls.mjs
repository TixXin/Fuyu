export const WEB_SCHEMES = Object.freeze(["https", "http"]);
export const OPEN_SCHEMES = Object.freeze(["https", "http", "mailto"]);

const SCHEME = /^([a-z][a-z0-9+.-]*):/;
const BAD_AUTHORITY = /[\s\\@%{}]/;

const fail = (error) => ({ error });

export function urlTarget(text, schemes = WEB_SCHEMES) {
  if (typeof text !== "string" || text === "") return fail("must be a URL");
  const open = text.indexOf("{{");
  const fixed = open === -1 ? text : text.slice(0, open);
  const match = SCHEME.exec(fixed);
  if (!match) return fail(`must start with a written-out, lowercase scheme (${schemes.join(", ")})`);
  const scheme = match[1];
  if (!schemes.includes(scheme)) return fail(`the scheme must be one of ${schemes.join(", ")}`);
  if (scheme === "mailto") return { scheme, host: null };
  if (!fixed.startsWith(`${scheme}://`)) return fail(`must be ${scheme}://<host>/…`);
  const rest = fixed.slice(scheme.length + 3);
  const end = rest.search(/[/?#]/);
  if (end === -1 && open !== -1) return fail("the host must be written out and end with /, ? or # before any {{…}}");
  const authority = end === -1 ? rest : rest.slice(0, end);
  if (authority === "" || BAD_AUTHORITY.test(authority)) return fail("the host must be written out, without a user name, spaces or backslashes");
  let url;
  try {
    url = new URL(`${scheme}://${authority}/`);
  } catch {
    return fail("the host is not valid");
  }
  if (url.username !== "" || url.password !== "" || url.hostname === "") return fail("the host is not valid");
  if (open === -1 && !URL.canParse(text)) return fail("is not a valid URL");
  return { scheme, host: url.host };
}
