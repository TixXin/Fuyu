import { PEER_WINDOW } from "../protocol.mjs";
import { accountsV1, SIGN_IN_TIMEOUT_SECONDS } from "../services.mjs";
import { serviceError } from "./services.mjs";

const RUST = {
  signIn: "pluginKernel.accountSignIn",
  status: "pluginKernel.accountStatus",
  request: "pluginKernel.accountRequest",
  signOut: "pluginKernel.accountSignOut",
};
const SIGN_IN_TIMEOUT_MS = (SIGN_IN_TIMEOUT_SECONDS + 30) * 1000;
const DEFAULT_ACCOUNT = "default";

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function ownerOf(method, caller) {
  if (caller?.window === PEER_WINDOW) {
    throw serviceError(
      "restricted",
      `accounts/v1 ${method}: a plugin installed by hand cannot use accounts/v1; install it from the market or trust it on the plugins page`,
      { service: accountsV1.name },
    );
  }
  if (caller?.window || typeof caller?.plugin !== "string" || !caller.plugin) {
    throw serviceError("forbidden", `accounts/v1 ${method}: only a plugin's host part signs in; its window asks its own host part instead`);
  }
  return caller.plugin;
}

function accountOf(params) {
  if (params === undefined || params === null) return null;
  if (!isObject(params)) throw serviceError("bad-params", "accounts/v1 takes { account? }");
  return typeof params.account === "string" ? params.account : null;
}

function hostOf(url) {
  try {
    return new URL(url).hostname.toLowerCase();
  } catch {
    return null;
  }
}

export function undeclaredHosts(provider, network) {
  return outside([provider?.authorizeUrl, provider?.exchangeUrl], network);
}

function outside(urls, network) {
  if (!Array.isArray(network)) return [];
  const allowed = network.map((host) => String(host).toLowerCase());
  const covers = (host) => allowed.some((rule) => rule === host || (rule.startsWith("*.") && host.endsWith(rule.slice(1))));
  return urls.map(hostOf).filter((host) => host && !covers(host));
}

export class PluginAccounts {
  constructor({ services, networkOf = () => null }) {
    this.services = services;
    this.networkOf = networkOf;
    this.rpc = null;
    this.handle = null;
    this.expired = new Set();
  }

  changed(plugin, account, reason) {
    const key = `${plugin}\n${account}`;
    if (reason === "expired") {
      if (this.expired.has(key)) return;
      this.expired.add(key);
    } else {
      this.expired.delete(key);
    }
    this.handle?.emit("changed", { account, signedIn: reason !== "signed-out", reason }, plugin);
  }

  install(ctx) {
    this.handle = this.services.provideBuiltin(ctx, accountsV1, {
      signIn: (params, caller) => {
        const plugin = ownerOf("signIn", caller);
        if (!isObject(params) || !isObject(params.provider)) throw serviceError("bad-params", "accounts/v1 signIn needs { provider: { authorizeUrl, exchangeUrl, clientId, scopes? } }");
        const outside = undeclaredHosts(params.provider, this.networkOf(plugin));
        if (outside.length) throw serviceError("forbidden", `accounts/v1 signIn: add ${outside.join(", ")} to fuyu.network before signing in there`, { hosts: outside });
        return this.ask("signIn", plugin, { provider: params.provider, account: accountOf(params) }, SIGN_IN_TIMEOUT_MS).then((status) => {
          this.changed(plugin, status?.account ?? accountOf(params) ?? DEFAULT_ACCOUNT, "signed-in");
          return status;
        });
      },
      status: (params, caller) => this.ask("status", ownerOf("status", caller), { account: accountOf(params) }),
      request: (params, caller) => {
        const plugin = ownerOf("request", caller);
        if (!isObject(params) || typeof params.url !== "string") throw serviceError("bad-params", "accounts/v1 request needs { url, method?, headers?, body? }");
        const hosts = outside([params.url], this.networkOf(plugin));
        if (hosts.length) throw serviceError("forbidden", `accounts/v1 request: add ${hosts.join(", ")} to fuyu.network before sending the account there`, { hosts });
        const headers = isObject(params.headers) ? Object.fromEntries(Object.entries(params.headers).filter(([, value]) => typeof value === "string")) : null;
        const account = accountOf(params);
        return this.ask("request", plugin, { account, url: params.url, method: typeof params.method === "string" ? params.method : null, headers, body: typeof params.body === "string" ? params.body : null }, 60_000).catch((error) => {
          if (error?.code === "expired") this.changed(plugin, account ?? DEFAULT_ACCOUNT, "expired");
          throw error;
        });
      },
      signOut: (params, caller) => {
        const plugin = ownerOf("signOut", caller);
        return this.ask("signOut", plugin, { account: accountOf(params) }).then((status) => {
          this.changed(plugin, status?.account ?? accountOf(params) ?? DEFAULT_ACCOUNT, "signed-out");
          return status;
        });
      },
    });
    return () => void this.handle?.dispose();
  }

  attach(rpc) {
    this.rpc = rpc;
  }

  async ask(method, plugin, params, timeoutMs) {
    if (!this.rpc) throw serviceError("not-ready", `accounts/v1 ${method}: the app is not connected`);
    try {
      return await this.rpc.call(RUST[method], { plugin, ...params }, timeoutMs ? { timeoutMs } : undefined);
    } catch (error) {
      const code = typeof error?.code === "string" && error.code ? error.code : "failed";
      throw serviceError(code, String(error?.message ?? error).replace(/^accounts\/v1: /, `accounts/v1 ${method}: `));
    }
  }
}
