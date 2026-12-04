const METHOD_PREFIX = /^([A-Z]+)\s+(\S.*)$/;

function bodyText(init) {
  const body = init?.body;
  if (body === undefined || body === null) return null;
  if (typeof body === "string") return body;
  if (body instanceof URLSearchParams) return body.toString();
  if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) return Buffer.from(body instanceof ArrayBuffer ? body : body.buffer).toString("utf8");
  return String(body);
}

function urlOf(input) {
  if (typeof input === "string") return input;
  if (input instanceof URL) return input.href;
  return String(input?.url ?? input?.href ?? input);
}

function matcher(match) {
  if (typeof match === "function") return match;
  if (match instanceof RegExp) return (request) => match.test(request.url);
  if (typeof match !== "string" || !match) throw new TypeError("a fetch route matches a URL string, a RegExp or a function of the request");
  const [, method = null, url = match] = METHOD_PREFIX.exec(match) ?? [];
  return (request) => {
    if (method && request.method !== method) return false;
    if (request.url === url) return true;
    if (!request.url.startsWith(url)) return false;
    return url.endsWith("/") || ["?", "#", "/"].includes(request.url[url.length]);
  };
}

export function json(data, init = {}) {
  const headers = new Headers(init.headers);
  if (!headers.has("content-type")) headers.set("content-type", "application/json");
  return new Response(JSON.stringify(data), { status: init.status ?? 200, statusText: init.statusText, headers });
}

async function answer(reply, request) {
  const value = typeof reply === "function" ? await reply(request) : reply;
  if (value instanceof Response) return value.bodyUsed ? value : value.clone();
  if (typeof value === "number") return new Response(null, { status: value });
  return json(value ?? null);
}

export class FakeFetch {
  constructor(busy) {
    this.busy = busy;
    this.routes = [];
    this.otherwise = null;
    this.requests = [];
    this.fetch = (input, init) => this.busy.track(`fetch ${urlOf(input)}`, this.respond(input, init));
  }

  route(match, reply) {
    this.routes.unshift({ test: matcher(match), reply });
    return this;
  }

  fallback(reply) {
    this.otherwise = reply ?? null;
    return this;
  }

  reset() {
    this.routes = [];
    this.otherwise = null;
    this.requests.length = 0;
    return this;
  }

  async respond(input, init) {
    const request = new Request(input, init);
    const record = { url: request.url, method: request.method, headers: Object.fromEntries(request.headers), body: bodyText(init) };
    this.requests.push(record);
    const route = this.routes.find((item) => item.test(request));
    const reply = route ? route.reply : this.otherwise;
    if (reply === null || reply === undefined) {
      throw new TypeError(`fetch failed: no fake answer for ${request.method} ${request.url}; add one with host.fetch.route(url, reply)`);
    }
    return answer(reply, request);
  }
}
