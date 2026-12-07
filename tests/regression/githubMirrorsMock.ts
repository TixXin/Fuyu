const GITHUB_MIRROR_SITES = [
  { id: "GitHub", prefix: "", direct: true },
  { id: "gh-proxy.org", prefix: "https://gh-proxy.org/", direct: false },
  { id: "gh-proxy.com", prefix: "https://gh-proxy.com/", direct: false },
  { id: "ghproxy.net", prefix: "https://ghproxy.net/", direct: false },
  { id: "ghfast.top", prefix: "https://ghfast.top/", direct: false },
  { id: "hk.gh-proxy.org", prefix: "https://hk.gh-proxy.org/", direct: false },
];

type ProbeEntry = {
  ok: boolean;
  latencyMs: number | null;
  status: number | null;
  error: string | null;
  checkedAt: number;
};

let state: {
  enabled: boolean;
  mode: "auto" | "fixed";
  fixedId: string | null;
  probed: Record<string, ProbeEntry>;
} = { enabled: true, mode: "auto", fixedId: null, probed: {} };

function buildView() {
  const probedKeys = Object.keys(state.probed);
  const ordered = GITHUB_MIRROR_SITES.map((site, index) => ({ ...site, index }));
  if (probedKeys.length > 0) {
    ordered.sort((a, b) => {
      const pa = state.probed[a.id];
      const pb = state.probed[b.id];
      const rank = (p?: ProbeEntry) => (p?.ok ? 0 : p ? 2 : 1);
      if (rank(pa) !== rank(pb)) return rank(pa) - rank(pb);
      if (pa?.ok && pb?.ok) return (pa.latencyMs ?? 1e9) - (pb.latencyMs ?? 1e9);
      return a.index - b.index;
    });
  }
  let order = state.enabled ? ordered.map((site) => site.id) : ["GitHub"];
  if (state.enabled && state.mode === "fixed" && state.fixedId) {
    order = [state.fixedId, ...order.filter((id) => id !== state.fixedId)];
  }
  const siteIds = [...order, ...GITHUB_MIRROR_SITES.map((site) => site.id).filter((id) => !order.includes(id))];
  const sites = siteIds.map((id) => {
    const meta = GITHUB_MIRROR_SITES.find((site) => site.id === id)!;
    const probe = state.probed[id];
    return {
      id: meta.id,
      prefix: meta.prefix,
      direct: meta.direct,
      ok: probe ? probe.ok : null,
      latencyMs: probe ? probe.latencyMs : null,
      status: probe ? probe.status : null,
      error: probe ? probe.error : null,
      checkedAt: probe ? probe.checkedAt : null,
    };
  });
  return { enabled: state.enabled, mode: state.mode, fixedId: state.fixedId, order, sites };
}

export function githubMirrorsMock(command: string, args: Record<string, unknown>) {
  if (command === "get_github_mirrors") return buildView();
  if (command === "save_github_mirrors") {
    const input = (args.input ?? {}) as Record<string, unknown>;
    const mode = input.mode === "fixed" ? "fixed" : "auto";
    const fixedId =
      typeof input.fixedId === "string" && GITHUB_MIRROR_SITES.some((site) => site.id === input.fixedId)
        ? input.fixedId
        : mode === "fixed"
          ? "gh-proxy.org"
          : null;
    state = { ...state, enabled: input.enabled !== false, mode, fixedId };
    return buildView();
  }
  const now = Date.now();
  state = {
    ...state,
    probed: {
      "gh-proxy.org": { ok: true, latencyMs: 68, status: 200, error: null, checkedAt: now },
      "hk.gh-proxy.org": { ok: true, latencyMs: 95, status: 200, error: null, checkedAt: now },
      "gh-proxy.com": { ok: true, latencyMs: 142, status: 200, error: null, checkedAt: now },
      "ghfast.top": { ok: true, latencyMs: 210, status: 200, error: null, checkedAt: now },
      GitHub: { ok: true, latencyMs: 380, status: 200, error: null, checkedAt: now },
      "ghproxy.net": { ok: false, latencyMs: null, status: null, error: "timeout", checkedAt: now },
    },
  };
  return buildView();
}
