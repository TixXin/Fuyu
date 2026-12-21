import { requireOptionalNativeModule } from "expo";
import { useEffect, useState } from "react";
import { DISCOVERY_SERVICE, fingerprint, readDiscovered, type DesktopInfo, type Endpoints } from "./client.ts";

type RawService = { name: string; port: number; addresses: string[]; txt: Record<string, string> };
type Subscription = { remove(): void };
type DiscoveryModule = {
  start(type: string): void;
  stop(): void;
  addListener(event: "onFound", listener: (service: RawService) => void): Subscription;
  addListener(event: "onLost", listener: (event: { name: string }) => void): Subscription;
};

export type FoundDesktop = { key: string; desktop: DesktopInfo; endpoints: Endpoints; fingerprint: string };

const native = requireOptionalNativeModule<DiscoveryModule>("FuyuDiscovery");

export const discoverySupported = native !== null;

export function watchDesktops(onChange: (found: FoundDesktop[]) => void): () => void {
  if (!native) return () => undefined;
  const byName = new Map<string, FoundDesktop>();
  const tickets = new Map<string, number>();
  const bump = (name: string) => {
    const next = (tickets.get(name) ?? 0) + 1;
    tickets.set(name, next);
    return next;
  };
  let stopped = false;
  const emit = () => onChange([...byName.values()]);
  const found = native.addListener("onFound", (service) => {
    const parsed = readDiscovered(service);
    if (!parsed) return;
    const ticket = bump(service.name);
    void fingerprint(parsed.desktop.publicKey).then(
      (value) => {
        if (stopped || tickets.get(service.name) !== ticket) return;
        byName.set(service.name, { key: service.name, ...parsed, fingerprint: value });
        emit();
      },
      () => undefined,
    );
  });
  const lost = native.addListener("onLost", ({ name }) => {
    bump(name);
    if (byName.delete(name)) emit();
  });
  native.start(DISCOVERY_SERVICE);
  return () => {
    stopped = true;
    found.remove();
    lost.remove();
    native.stop();
  };
}

export function useFoundDesktops(enabled: boolean): FoundDesktop[] {
  const [found, setFound] = useState<FoundDesktop[]>([]);
  useEffect(() => {
    if (!enabled) {
      setFound([]);
      return undefined;
    }
    return watchDesktops(setFound);
  }, [enabled]);
  return found;
}
