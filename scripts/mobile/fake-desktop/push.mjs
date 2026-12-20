const PUSH_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const PUSH_KINDS = ["approval", "attention", "done", "error"];
const MAX_LOG = 30;
const ALIASES = { claude: "claudeCode", claudecode: "claudeCode", "claude-code": "claudeCode", agy: "antigravity" };

export const PUSH_EVENT_KINDS = ["approval", "attention", "done", "error", "quota"];

export function buildFakePushEvent(kind, desktopName, provider, sessionId) {
  const templates = {
    approval: { title: `${desktopName} · Claude Code 等你批准`, body: "Bash: pnpm test:changed" },
    attention: { title: `${desktopName} · 写 0.9 发版说明 等你回复`, body: "草稿写好了，要不要加上截图？" },
    done: { title: `${desktopName} · api migration to v2 这一轮做完了`, body: "All 42 tests pass." },
    error: { title: `${desktopName} · 升级依赖 出错了`, body: "安装失败：网络超时。" },
    quota: { title: `${desktopName} · Claude Code 额度用完`, body: "额度用完，18:00 刷新。等刷新后再继续就行。" },
  };
  const copy = templates[kind] ?? templates.done;
  return { kind, provider, sessionId, title: copy.title, body: copy.body };
}

export function formatPushResults(results) {
  return results.map((item) => {
    const head = `[${item.kind}] ${item.deviceId} (${item.session ?? "desktop"}) -> ${item.outcome}${item.coalesced > 1 ? ` (合并 ${item.coalesced} 次)` : ""}`;
    if (!item.decrypted) return head;
    return `${head}\n  手机解密：${item.decrypted.title} | ${item.decrypted.body} -> ${JSON.stringify(item.decrypted.open)}\n  服务器所见：${JSON.stringify(item.serverView.aps.alert)} + 密文信封`;
  }).join("\n");
}

function canonicalProvider(provider) {
  const clean = String(provider ?? "").trim();
  return ALIASES[clean.toLowerCase()] ?? clean;
}

function muteKey(ref) {
  return `${canonicalProvider(ref.provider)}\u0000${ref.sessionId}`;
}

function cleanKinds(value) {
  if (!Array.isArray(value)) return [...PUSH_KINDS];
  return PUSH_KINDS.filter((kind) => value.includes(kind));
}

function cleanMuted(value) {
  if (!Array.isArray(value)) return [];
  const seen = new Set();
  const out = [];
  for (const item of value) {
    if (!item || typeof item !== "object") continue;
    const provider = typeof item.provider === "string" ? item.provider.trim() : "";
    const sessionId = typeof item.sessionId === "string" ? item.sessionId.trim() : "";
    if (!provider || !sessionId) continue;
    const key = muteKey({ provider, sessionId });
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ provider, sessionId });
  }
  return out;
}

function kindAllowed(entry, kind) {
  if (entry.kinds.includes(kind)) return true;
  if (kind === "attention" && entry.prefsVersion !== 2 && entry.kinds.includes("done")) return true;
  return false;
}

export function createFakePush(state) {
  const devices = new Map();
  const log = [];

  const ensure = (deviceId) => {
    const id = deviceId || "fake-phone";
    let entry = devices.get(id);
    if (!entry) {
      entry = {
        deviceId: id,
        registered: false,
        platform: "apns",
        environment: "sandbox",
        language: "zh",
        kinds: [...PUSH_KINDS],
        mutedSessions: [],
        prefsVersion: 2,
        foreground: false,
        viewing: null,
        expiresAt: 0,
      };
      devices.set(id, entry);
    }
    return entry;
  };

  function record(entry) {
    log.push(entry);
    if (log.length > MAX_LOG) log.shift();
  }

  return {
    register(deviceId, params) {
      const entry = ensure(deviceId);
      const kinds = cleanKinds(params?.kinds);
      const mutedSessions = params?.mutedSessions !== undefined ? cleanMuted(params.mutedSessions) : entry.mutedSessions;
      const prefsVersion = typeof params?.prefsVersion === "number" ? params.prefsVersion : 1;
      if (state.failing.get("push.register") === "NO_GATEWAY") {
        return { registered: false, reason: "NO_GATEWAY" };
      }
      entry.registered = true;
      entry.platform = params?.platform === "fcm" ? "fcm" : "apns";
      entry.environment = params?.environment === "production" ? "production" : "sandbox";
      entry.language = String(params?.language ?? "").toLowerCase().startsWith("zh") ? "zh" : "en";
      entry.kinds = kinds;
      entry.mutedSessions = mutedSessions;
      entry.prefsVersion = prefsVersion;
      entry.expiresAt = Date.now() + PUSH_TTL_MS;
      console.log(`[push] register ${entry.deviceId} ${entry.platform} ${entry.language} kinds=${kinds.join(",")} muted=${mutedSessions.length}`);
      return { registered: true, kinds, expiresAt: entry.expiresAt };
    },

    setPrefs(deviceId, params) {
      const entry = ensure(deviceId);
      if (params?.kinds !== undefined) entry.kinds = cleanKinds(params.kinds);
      if (params?.mutedSessions !== undefined) entry.mutedSessions = cleanMuted(params.mutedSessions);
      if (typeof params?.prefsVersion === "number") entry.prefsVersion = params.prefsVersion;
      console.log(`[push] setPrefs ${entry.deviceId} kinds=${entry.kinds.join(",")} muted=${entry.mutedSessions.length}`);
      return { ok: true, registered: entry.registered, kinds: entry.kinds, mutedSessions: entry.mutedSessions };
    },

    unregister(deviceId) {
      devices.delete(deviceId || "fake-phone");
      return { registered: false };
    },

    status(deviceId) {
      const entry = devices.get(deviceId || "fake-phone");
      if (!entry?.registered) return { gateway: true, registered: false };
      return {
        gateway: true,
        registered: true,
        kinds: entry.kinds,
        expiresAt: entry.expiresAt,
        ...(entry.mutedSessions.length ? { mutedCount: entry.mutedSessions.length } : {}),
      };
    },

    presence(deviceId, params) {
      const entry = ensure(deviceId);
      const foreground = params?.foreground === true;
      entry.foreground = foreground;
      if (!foreground) {
        entry.viewing = null;
      } else if (params?.viewing === null) {
        entry.viewing = null;
      } else if (params?.viewing && typeof params.viewing === "object") {
        entry.viewing = { provider: String(params.viewing.provider ?? ""), sessionId: String(params.viewing.sessionId ?? "") };
      }
      console.log(`[push] presence ${entry.deviceId} fg=${foreground} viewing=${entry.viewing ? `${entry.viewing.provider}:${entry.viewing.sessionId}` : "none"}`);
      return params?.viewing === undefined ? { foreground } : { foreground, viewing: entry.viewing };
    },

    simulateEvent({ kind, provider, sessionId, title, body, coalesced = 1 }) {
      const pushKind = kind === "quota" ? "error" : kind;
      const target = provider && sessionId ? { provider, sessionId } : null;
      const results = [];
      const list = devices.size ? [...devices.values()] : [ensure("no-phone-registered")];
      for (const entry of list) {
        let outcome = "delivered";
        if (!entry.registered) outcome = "skipped:not-registered";
        else if (!kindAllowed(entry, pushKind)) outcome = `skipped:kind-disabled(${pushKind})`;
        else if (pushKind !== "approval" && target && entry.mutedSessions.some((item) => muteKey(item) === muteKey(target))) outcome = "skipped:session-muted";
        else if (entry.foreground) {
          if (!entry.viewing) outcome = "skipped:app-foreground";
          else if (!target || muteKey(entry.viewing) === muteKey(target)) outcome = "skipped:viewing-session";
        }
        const serverView = outcome === "delivered"
          ? { aps: { alert: { "title-loc-key": "fuyu.push.title", "loc-key": "fuyu.push.body" }, "mutable-content": 1 }, fuyu: { v: 1, d: "fake-desktop", n: "<random-12b>", c: "<aes-256-gcm-ciphertext>" } }
          : null;
        const item = {
          at: Date.now(),
          deviceId: entry.deviceId,
          kind,
          pushKind,
          session: target ? `${target.provider}:${target.sessionId}` : null,
          outcome,
          coalesced,
          decrypted: outcome === "delivered" ? { title, body, open: target ? { screen: kind === "approval" ? "approval" : "session", ...target } : { screen: "home" } } : null,
          serverView,
        };
        record(item);
        results.push(item);
      }
      return results;
    },

    formatState() {
      if (!devices.size) return "尚无手机登记推送或上报在线状态（在手机端打开锁屏提醒后连上假电脑即可看到）";
      return [...devices.values()].map((entry) => {
        const muted = entry.mutedSessions.length ? entry.mutedSessions.map((item) => `${item.provider}:${item.sessionId}`).join(", ") : "无";
        const viewing = entry.viewing ? `${entry.viewing.provider}:${entry.viewing.sessionId}` : "无";
        return `${entry.deviceId} · registered=${entry.registered} · kinds=[${entry.kinds.join(",")}] · muted=[${muted}] · fg=${entry.foreground} · viewing=${viewing}`;
      }).join("\n");
    },

    formatLog() {
      if (!log.length) return "还没有推送记录";
      return log.map((item, idx) => {
        const summary = `${idx + 1}. [${item.kind}] ${item.session ?? "desktop"} -> ${item.outcome}${item.coalesced > 1 ? ` (合并 ${item.coalesced} 次)` : ""}`;
        if (!item.decrypted) return summary;
        return `${summary}\n   手机解密：${item.decrypted.title} | ${item.decrypted.body}\n   服务器所见：固定文案 ${JSON.stringify(item.serverView.aps.alert)} + 密文信封`;
      }).join("\n");
    },
  };
}
