import type { Context } from "@fuyu/plugin-base";
import {
  fuyuCountdownV1,
  type FuyuCountdownEntry,
  type FuyuCountdownListResult,
  type FuyuCountdownPrimaryResult,
} from "@fuyu/plugin-services";
import { daysDelta, effectiveDate, primaryCountdown, type CountdownItem, type CountdownSnapshot } from "./model.ts";

function toPublicEntry(item: CountdownItem, at: number): FuyuCountdownEntry {
  const effective = effectiveDate(item, at);
  const delta = daysDelta(effective, at);
  return {
    id: item.id,
    title: item.title,
    date: item.date,
    effectiveDate: effective,
    daysLeft: delta,
    past: delta < 0,
    today: delta === 0,
    calendar: item.calendar === "lunar" ? "lunar" : "solar",
    ...(item.calendar === "lunar" && item.lunar ? { lunar: { ...item.lunar } } : {}),
    pinned: item.pinned,
    kind: item.kind,
    repeat: item.repeat,
    ...(item.repeatRule ? { repeatRule: item.repeatRule } : {}),
  };
}

export function buildCountdownList(snapshot: CountdownSnapshot): FuyuCountdownListResult {
  const primary = primaryCountdown(snapshot.items, snapshot.at);
  return {
    items: snapshot.items.map((item) => toPublicEntry(item, snapshot.at)),
    primaryId: primary?.id ?? null,
    sample: Boolean(snapshot.sample),
    at: snapshot.at,
  };
}

export function buildCountdownPrimary(snapshot: CountdownSnapshot): FuyuCountdownPrimaryResult {
  const primary = primaryCountdown(snapshot.items, snapshot.at);
  return {
    item: primary ? toPublicEntry(primary, snapshot.at) : null,
    total: snapshot.items.length,
    sample: Boolean(snapshot.sample),
    at: snapshot.at,
  };
}

export function registerCountdownService(
  ctx: Context,
  getSnapshot: () => CountdownSnapshot,
): { notifyChanged: (snapshot: CountdownSnapshot) => void } {
  const services = (ctx as unknown as { services?: { provide?: Context["services"]["provide"] } }).services;
  if (typeof services?.provide !== "function") {
    return { notifyChanged: () => {} };
  }
  const provider = services.provide(fuyuCountdownV1, {
    list: () => buildCountdownList(getSnapshot()),
    primary: () => buildCountdownPrimary(getSnapshot()),
  });
  return {
    notifyChanged(snapshot) {
      try {
        provider.emit("changed", buildCountdownList(snapshot));
      } catch {
        return;
      }
    },
  };
}
