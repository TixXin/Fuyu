import { execFileSync } from "node:child_process";
import dns from "node:dns";
import https from "node:https";
import { networkInterfaces } from "node:os";
import { Readable } from "node:stream";

const TRACE_URL = "https://www.cloudflare.com/cdn-cgi/trace";
const REDIRECTS = new Set([301, 302, 303, 307, 308]);
const MAX_REDIRECTS = 10;

function dhcpDns(name) {
  return execFileSync("/usr/sbin/ipconfig", ["getoption", name, "domain_name_server"], { encoding: "utf8" }).trim();
}

function createBoundFetch(name) {
  const local = networkInterfaces()[name]?.find((item) => item.family === "IPv4" && !item.internal)?.address;
  if (!local) throw new Error(`Network interface ${name} has no IPv4 address`);
  const resolver = new dns.promises.Resolver({ timeout: 3000, tries: 2 });
  resolver.setServers([dhcpDns(name)]);
  resolver.setLocalAddress(local);
  const agent = new https.Agent({ keepAlive: true });
  const lookup = (host, options, callback) => {
    resolver.resolve4(host).then(
      (found) => (options.all ? callback(null, found.map((address) => ({ address, family: 4 }))) : callback(null, found[0], 4)),
      callback,
    );
  };
  const send = (url, { method = "GET", headers = {}, signal }) =>
    new Promise((resolve, reject) => {
      https
        .request(url, { method, headers, signal, agent, lookup, localAddress: local }, resolve)
        .once("error", reject)
        .end();
    });
  return {
    resolve: async (host) => (await resolver.resolve4(host))[0],
    async fetch(url, init = {}) {
      let current = new URL(url);
      for (let hop = 0; hop <= MAX_REDIRECTS; hop += 1) {
        const res = await send(current, init);
        if (!REDIRECTS.has(res.statusCode) || !res.headers.location) {
          return new Response(Readable.toWeb(res), { status: res.statusCode, headers: Object.entries(res.headers).filter(([, value]) => typeof value === "string") });
        }
        res.resume();
        current = new URL(res.headers.location, current);
      }
      throw new Error("too many redirects");
    },
  };
}

async function exitCountry(fetchImpl) {
  const res = await fetchImpl(TRACE_URL, { signal: AbortSignal.timeout(10_000) });
  return (await res.text()).match(/^loc=(\w+)$/m)?.[1] ?? null;
}

export async function bindNetwork(name, usualFetch) {
  const network = createBoundFetch(name);
  const usual = await exitCountry(usualFetch).catch(() => null);
  const bound = await exitCountry(network.fetch);
  if (bound !== "CN") throw new Error(`Binding ${name} still leaves through ${bound}; the proxy was not bypassed`);
  return { ...network, exit: { interface: name, usual, bound } };
}
