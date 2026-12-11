import type { MobileCard, MobileDeclaredPlugin, MobileSurfaceAuditEntry, MobileSurfaceAuditOutcome, MobileSurfaceDeclaration, MobileSurfaceGrant, MobileSurfaceLevel, MobileSurfaceRateBucket } from "@fuyu/plugin-services";
import type { DesktopGateway, Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import { text } from "./model.ts";

type Params = Record<string, unknown>;
type Title = { "zh-CN"?: string; en?: string } | null;
type CallSite = { plugin: string; device: string; level: MobileSurfaceLevel; method: string };

export interface GrantsClient {
  surfaces(): Promise<{ plugins: MobileDeclaredPlugin[] }>;
  grants(): Promise<{ grants: MobileSurfaceGrant[] }>;
  authorize(params: CallSite & { bucket?: MobileSurfaceRateBucket }): Promise<unknown>;
  record(params: CallSite & { outcome: MobileSurfaceAuditOutcome }): Promise<unknown>;
  audit(): Promise<{ entries: MobileSurfaceAuditEntry[] }>;
  revoke(params: { plugin: string; level: MobileSurfaceLevel }): Promise<{ grants: MobileSurfaceGrant[] }>;
  on(event: "changed", listener: (data: { grants: MobileSurfaceGrant[] }) => void): () => unknown;
}

export interface SurfaceCaller {
  deviceId: string;
  link: string | null;
  name: string;
}

export interface SurfaceMethod {
  level: MobileSurfaceLevel;
  bucket?: MobileSurfaceRateBucket;
  quiet?: boolean;
  stream?: boolean;
  run(params: Params, caller: SurfaceCaller): unknown;
}

export interface BuiltinSurface {
  plugin: string;
  surface: string;
  title: Title;
  card: MobileCard | null;
  methods: Record<string, SurfaceMethod>;
  events: string[];
}

export interface ExternalCall {
  id: string;
  surface: string;
  method: string;
  level: MobileSurfaceLevel;
  params: unknown;
  device: string;
}

interface External {
  plugin: string;
  declared: MobileSurfaceDeclaration;
  card: MobileCard | null;
}

export const SURFACES_EVENT = "surfaces.changed";
const NAME = /^[A-Za-z][A-Za-z0-9]{0,31}$/;

export function surfaceError(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

function gateCode(error: unknown): string {
  const code = (error as { code?: unknown })?.code;
  if (code === "permission-denied") return "NOT_GRANTED";
  if (code === "rate-limited") return "RATE_LIMITED";
  return "UNAVAILABLE";
}

const LEVELS: MobileSurfaceLevel[] = ["read", "write", "control"];

const keyOf = (plugin: string, surface: string) => `${plugin}\u0000${surface}`;

export class SurfaceHub {
  readonly builtins = new Map<string, BuiltinSurface>();
  readonly externals = new Map<string, External>();
  readonly watching = new Map<string, Set<string>>();
  granted = new Map<string, MobileSurfaceGrant>();
  gateway: DesktopGateway | null = null;
  dispatch: ((plugin: string, call: Omit<ExternalCall, "id">) => Promise<unknown>) | null = null;
  readonly grants: GrantsClient | null;

  constructor(grants: GrantsClient | null) {
    this.grants = grants;
  }

  addBuiltin(surface: BuiltinSurface): void {
    this.builtins.set(keyOf(surface.plugin, surface.surface), surface);
  }

  async refreshGrants(): Promise<void> {
    if (!this.grants) return;
    const { grants } = await this.grants.grants();
    this.setGrants(grants);
  }

  setGrants(grants: MobileSurfaceGrant[]): void {
    this.granted = new Map(grants.map((grant) => [grant.pluginId, grant]));
    void this.listChanged();
  }

  async declared(plugin: string): Promise<MobileDeclaredPlugin | null> {
    if (!this.grants) return null;
    const { plugins } = await this.grants.surfaces();
    return plugins.find((item) => item.plugin === plugin) ?? null;
  }

  register(plugin: string, declared: MobileSurfaceDeclaration, card: MobileCard | null): void {
    this.externals.set(keyOf(plugin, declared.id), { plugin, declared, card });
    void this.listChanged();
  }

  unregister(plugin: string, surface: string): boolean {
    const removed = this.externals.delete(keyOf(plugin, surface));
    if (removed) void this.listChanged();
    return removed;
  }

  allowed(plugin: string): Record<MobileSurfaceLevel, boolean> {
    const grant = this.granted.get(plugin);
    return { read: grant?.read === true, write: grant?.write === true, control: grant?.control === true };
  }

  async list(): Promise<{ surfaces: unknown[] }> {
    const declared = this.grants ? (await this.grants.surfaces()).plugins : [];
    const titles = new Map<string, Title>(declared.map((item) => [item.plugin, item.displayName]));
    const builtins = [...this.builtins.values()].map((item) => ({
      plugin: item.plugin,
      surface: item.surface,
      title: item.title,
      card: item.card,
      methods: Object.entries(item.methods).map(([name, method]) => ({ name, level: method.level })),
      events: item.events,
      allowed: this.allowed(item.plugin),
    }));
    const externals = [...this.externals.values()]
      .filter((item) => titles.has(item.plugin))
      .map((item) => ({
        plugin: item.plugin,
        surface: item.declared.id,
        title: titles.get(item.plugin) ?? null,
        card: item.card,
        methods: item.declared.methods.map((name) => ({ name, level: item.declared.level })),
        events: item.declared.events ?? [],
        allowed: this.allowed(item.plugin),
      }));
    return { surfaces: [...builtins, ...externals] };
  }

  private deviceName(deviceId: string): string {
    return this.gateway?.listDevices().find((device) => device.id === deviceId)?.name ?? deviceId;
  }

  private linkOf(deviceId: string): string | null {
    return this.gateway?.listDevices().find((device) => device.id === deviceId)?.link ?? null;
  }

  watched(plugin: string, surface: string): boolean {
    return (this.watching.get(keyOf(plugin, surface))?.size ?? 0) > 0;
  }

  private target(params: Params): { plugin: string; surface: string } {
    return { plugin: text(params, "plugin", 214) as string, surface: text(params, "surface", 32) as string };
  }

  private async authorize(site: CallSite, bucket?: MobileSurfaceRateBucket): Promise<void> {
    if (!this.grants) throw surfaceError("UNAVAILABLE", "the grant table is not available");
    try {
      await this.grants.authorize(bucket ? { ...site, bucket } : site);
    } catch (error) {
      throw surfaceError(gateCode(error), (error as Error)?.message ?? String(error));
    }
  }

  async call(params: Params, deviceId: string): Promise<unknown> {
    const { plugin, surface } = this.target(params);
    const method = text(params, "method", 32) as string;
    if (!NAME.test(method)) throw surfaceError("BAD_PARAMS", "method must be a name like getQuotes");
    const builtin = this.builtins.get(keyOf(plugin, surface));
    const external = builtin ? null : this.externals.get(keyOf(plugin, surface));
    if (!builtin && !external) throw surfaceError("UNKNOWN_SURFACE", `no surface ${surface} from ${plugin}`);
    const entry = builtin && Object.hasOwn(builtin.methods, method) ? builtin.methods[method] : null;
    if (builtin ? !entry : !external?.declared.methods.includes(method)) throw surfaceError("NOT_DECLARED", `${plugin} does not offer ${method} on ${surface}`);
    const level = entry?.level ?? (external as External).declared.level;
    const site: CallSite = { plugin, device: this.deviceName(deviceId), level, method };
    const inner = params.params ?? {};
    const own = inner && typeof inner === "object" && !Array.isArray(inner) ? (inner as Params) : {};
    const caller: SurfaceCaller = { deviceId, link: this.linkOf(deviceId), name: site.device };
    if (entry?.stream) {
      if (!this.allowed(plugin)[level]) throw surfaceError("NOT_GRANTED", `${plugin} has no ${level} grant`);
      return await entry.run(own, caller);
    }
    await this.authorize(site, entry?.bucket ?? (level === "read" ? undefined : "discrete"));
    let outcome: MobileSurfaceAuditOutcome = "succeeded";
    try {
      if (entry) return await entry.run(own, caller);
      if (!this.dispatch) throw surfaceError("UNAVAILABLE", "plugins cannot answer the phone yet");
      return await this.dispatch(plugin, { surface, method, level, params: inner, device: site.device });
    } catch (error) {
      outcome = "failed";
      throw error;
    } finally {
      if (level !== "read" && !entry?.quiet) void this.grants?.record({ ...site, outcome }).catch(() => undefined);
    }
  }

  async subscribe(params: Params, deviceId: string): Promise<{ watching: boolean }> {
    const { plugin, surface } = this.target(params);
    if (!this.builtins.has(keyOf(plugin, surface)) && !this.externals.has(keyOf(plugin, surface))) throw surfaceError("UNKNOWN_SURFACE", `no surface ${surface} from ${plugin}`);
    await this.authorize({ plugin, device: this.deviceName(deviceId), level: "read", method: "subscribe" });
    const key = keyOf(plugin, surface);
    const devices = this.watching.get(key) ?? new Set<string>();
    devices.add(deviceId);
    this.watching.set(key, devices);
    return { watching: true };
  }

  unsubscribe(params: Params, deviceId: string): { watching: boolean } {
    const { plugin, surface } = this.target(params);
    const key = keyOf(plugin, surface);
    this.watching.get(key)?.delete(deviceId);
    if (this.watching.get(key)?.size === 0) this.watching.delete(key);
    return { watching: false };
  }

  keepOnly(active: Set<string>): void {
    for (const [key, devices] of [...this.watching]) {
      for (const deviceId of [...devices]) if (!active.has(deviceId)) devices.delete(deviceId);
      if (devices.size === 0) this.watching.delete(key);
    }
  }

  async publish(plugin: string, surface: string, event: string, data: unknown): Promise<number> {
    const devices = this.watching.get(keyOf(plugin, surface));
    if (!devices?.size || !this.gateway || !this.allowed(plugin).read) return 0;
    return this.gateway.emit(SURFACES_EVENT, { plugin, surface, event, data: data ?? null }, (session) => devices.has(session.deviceId));
  }

  async listChanged(): Promise<number> {
    if (!this.gateway) return 0;
    return this.gateway.emit(SURFACES_EVENT, { list: true }).catch(() => 0);
  }

  async audit(): Promise<{ entries: unknown[] }> {
    if (!this.grants) throw surfaceError("UNAVAILABLE", "the grant table is not available");
    const { entries } = await this.grants.audit();
    return { entries: entries.map(({ at, device, pluginId, level, method, outcome }) => ({ at, device, plugin: pluginId, level, method, outcome })) };
  }

  async revoke(params: Params): Promise<{ allowed: Record<MobileSurfaceLevel, boolean> }> {
    if (!this.grants) throw surfaceError("UNAVAILABLE", "the grant table is not available");
    const plugin = text(params, "plugin", 214) as string;
    const level = params.level as MobileSurfaceLevel;
    if (!LEVELS.includes(level)) throw surfaceError("BAD_PARAMS", "level must be read, write or control");
    const { grants } = await this.grants.revoke({ plugin, level });
    this.setGrants(grants);
    return { allowed: this.allowed(plugin) };
  }

  handlers(): Record<string, Handler> {
    return {
      "surfaces.list": () => this.list(),
      "surfaces.call": (params, { deviceId }) => this.call(params, deviceId),
      "surfaces.subscribe": (params, { deviceId }) => this.subscribe(params, deviceId),
      "surfaces.unsubscribe": (params, { deviceId }) => this.unsubscribe(params, deviceId),
      "surfaces.audit": () => this.audit(),
      "surfaces.revoke": (params) => this.revoke(params),
    };
  }
}
