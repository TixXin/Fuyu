import type { MobileCard, MobileDeclaredPlugin, MobileSurfaceLevel } from "@fuyu/plugin-services";
import type { ViewAdaptWarning, ViewDocument } from "@fuyu/plugin-view";
import type { Locale } from "./locale.ts";
import { staleAfterOf, viewCard, viewMethods, VIEW_RUN, VIEW_RUN_DANGER, type ViewCard, type ViewItemTarget } from "./viewCard.ts";

export interface CommandsClient {
  view(params: { plugin: string; command: string; viewId?: string; locale?: Locale }): Promise<{ viewId: string; view: unknown }>;
  action(params: { plugin: string; command: string; viewId: string; action: string; item?: { id: string; section: string | null }; values?: Record<string, unknown> }): Promise<unknown>;
  run?(params: { plugin: string; command: string; args?: unknown }): Promise<unknown>;
  closeView(params: { viewId: string }): Promise<unknown>;
}

export interface ViewSlot {
  plugin: string;
  surface: string;
  command: string;
  level: MobileSurfaceLevel;
  staleAfterMs: number | undefined;
  viewId: string | null;
  card: MobileCard | null;
  view: ViewDocument | null;
  warnings: readonly ViewAdaptWarning[];
  items: Map<string, ViewItemTarget>;
  updatedAt: number | null;
  error: { code: string; message: string } | null;
  inflight: Promise<void> | null;
}

export const VIEW_REUSE_MS = 15_000;

const keyOf = (plugin: string, surface: string) => `${plugin}\u0000${surface}`;

function errorOf(error: unknown): { code: string; message: string } {
  const code = (error as { code?: unknown })?.code;
  return { code: typeof code === "string" ? code : "failed", message: String((error as Error)?.message ?? error).slice(0, 200) };
}

function failure(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

export class ViewSurfaces {
  readonly slots = new Map<string, ViewSlot>();
  private readonly commands: () => CommandsClient | null;
  private readonly locale: () => Locale;
  private readonly changed: () => void;
  private readonly now: () => number;

  constructor(options: { commands: () => CommandsClient | null; locale: () => Locale; changed: () => void; now?: () => number }) {
    this.commands = options.commands;
    this.locale = options.locale;
    this.changed = options.changed;
    this.now = options.now ?? Date.now;
  }

  get(plugin: string, surface: string): ViewSlot | undefined {
    return this.slots.get(keyOf(plugin, surface));
  }

  sync(declared: MobileDeclaredPlugin[]): ViewSlot[] {
    const wanted = new Set<string>();
    for (const item of declared) {
      for (const surface of item.surfaces) {
        if (typeof surface.view !== "string" || !surface.view) continue;
        const key = keyOf(item.plugin, surface.id);
        wanted.add(key);
        const staleAfterMs = staleAfterOf(surface.staleAfterMs);
        let slot = this.slots.get(key);
        if (!slot || slot.command !== surface.view || slot.level !== surface.level) {
          if (slot) this.close(slot);
          slot = { plugin: item.plugin, surface: surface.id, command: surface.view, level: surface.level, staleAfterMs, viewId: null, card: null, view: null, warnings: [], items: new Map(), updatedAt: null, error: null, inflight: null };
          this.slots.set(key, slot);
        }
        slot.staleAfterMs = staleAfterMs;
        if (!slot.inflight && (slot.updatedAt === null || this.now() - slot.updatedAt > VIEW_REUSE_MS)) void this.refresh(slot).catch(() => undefined);
      }
    }
    for (const [key, slot] of [...this.slots]) {
      if (wanted.has(key)) continue;
      this.close(slot);
      this.slots.delete(key);
    }
    return [...this.slots.values()];
  }

  methods(slot: ViewSlot) {
    return viewMethods(slot.level);
  }

  refresh(slot: ViewSlot): Promise<void> {
    if (slot.inflight) return slot.inflight;
    const client = this.commands();
    if (!client) {
      slot.error = { code: "UNAVAILABLE", message: "this Fuyu has no command views" };
      return Promise.resolve();
    }
    const before = JSON.stringify(slot.card) + JSON.stringify(slot.error);
    const run = async () => {
      try {
        const answer = await client.view({ plugin: slot.plugin, command: slot.command, ...(slot.viewId ? { viewId: slot.viewId } : {}), locale: this.locale() });
        slot.viewId = answer.viewId;
        const built: ViewCard | null = viewCard(answer.view, this.locale(), slot.staleAfterMs);
        if (!built) {
          slot.error = { code: "UNSUPPORTED_VIEW", message: "this view cannot be represented on the phone" };
        } else {
          slot.card = built.card;
          slot.view = built.view;
          slot.warnings = built.warnings;
          slot.items = built.items;
          slot.error = null;
        }
        slot.updatedAt = this.now();
      } catch (error) {
        const info = errorOf(error);
        if (info.code === "not-found") slot.viewId = null;
        slot.error = info;
      } finally {
        slot.inflight = null;
        if (before !== JSON.stringify(slot.card) + JSON.stringify(slot.error)) this.changed();
      }
    };
    slot.inflight = run();
    return slot.inflight;
  }

  async run(slot: ViewSlot, method: string, params: Record<string, unknown>): Promise<{ ok: true; message?: string }> {
    const client = this.commands();
    if (!client) throw failure("UNAVAILABLE", "this Fuyu has no command views");
    const id = typeof params.id === "string" ? params.id : "";
    const target = slot.items.get(id);
    if (!target || !target.action || !slot.viewId) throw failure("NOT_FOUND", "that item is not in the view any more");
    const danger = target.action.destructive;
    if ((method === VIEW_RUN_DANGER) !== danger || (method !== VIEW_RUN && method !== VIEW_RUN_DANGER)) {
      throw failure("BAD_PARAMS", danger ? "this action needs runDanger" : "this action needs run");
    }
    let result: unknown;
    try {
      if (target.action.dispatchKind === "command" && target.action.command && typeof client.run === "function") {
        result = await client.run({
          plugin: slot.plugin,
          command: target.action.command,
          ...(target.action.args === undefined ? {} : { args: target.action.args }),
        });
      } else {
        const values = params.value === undefined ? undefined : { value: params.value };
        result = await client.action({
          plugin: slot.plugin,
          command: slot.command,
          viewId: slot.viewId,
          action: target.action.id,
          item: { id, section: target.section },
          ...(values ? { values } : {}),
        });
      }
    } catch (error) {
      const info = errorOf(error);
      throw failure(info.code === "not-found" ? "NOT_FOUND" : info.code === "timeout" ? "TIMEOUT" : "FAILED", info.message);
    }
    void this.refresh(slot).catch(() => undefined);
    const message = (result as { message?: unknown } | null)?.message;
    return { ok: true, ...(typeof message === "string" && message ? { message: message.slice(0, 200) } : {}) };
  }

  close(slot: ViewSlot): void {
    if (slot.viewId) void this.commands()?.closeView({ viewId: slot.viewId }).catch(() => undefined);
    slot.viewId = null;
  }

  stop(): void {
    for (const slot of this.slots.values()) this.close(slot);
    this.slots.clear();
  }
}
