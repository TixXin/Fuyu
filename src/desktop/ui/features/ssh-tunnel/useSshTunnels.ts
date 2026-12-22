import { useCallback, useEffect, useRef, useState } from "react";
import { useErrorText } from "../../i18n";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { checkSshTunnelPort, getSshTunnels, setSshTunnel, type SshTunnelHost } from "./api";

const STATUS_POLL_MS = 3_000;

export type TakenPort = { host: string; port: number; unchecked: string | null };

export function useSshTunnels() {
  const errorText = useErrorText();
  const [hosts, setHosts] = useState<SshTunnelHost[] | null>(null);
  const [error, setError] = useState("");
  const [checking, setChecking] = useState<readonly string[]>([]);
  const [taken, setTaken] = useState<readonly TakenPort[]>([]);
  const checks = useRef(new Map<string, number>());

  const refresh = useCallback(() => {
    getSshTunnels()
      .then((next) => setHosts(Array.isArray(next) ? next : []))
      .catch((reason: unknown) => {
        setHosts((current) => current ?? []);
        setError(errorText(reason));
      });
  }, [errorText]);

  useEffect(() => {
    refresh();
    return visibilityInterval(refresh, STATUS_POLL_MS);
  }, [refresh]);

  const save = (host: string, enabled: boolean, port: number | null) =>
    void setSshTunnel(host, enabled, port)
      .then((next) => {
        setError("");
        setHosts(next);
      })
      .catch((reason: unknown) => setError(errorText(reason)));

  const supersede = (host: string) => {
    const check = (checks.current.get(host) ?? 0) + 1;
    checks.current.set(host, check);
    setChecking((current) => current.filter((other) => other !== host));
    setTaken((current) => current.filter((question) => question.host !== host));
    return check;
  };

  const switchOff = (host: string, port: number | null) => {
    supersede(host);
    save(host, false, port);
  };

  const switchOn = (host: string, port: number) => {
    const check = supersede(host);
    const finish = (then: () => void) => {
      if (checks.current.get(host) !== check) return;
      setChecking((current) => current.filter((other) => other !== host));
      then();
    };
    const ask = (unchecked: string | null) => setTaken((current) => [...current, { host, port, unchecked }]);
    setChecking((current) => [...current, host]);
    checkSshTunnelPort(host, port).then(
      (inUse) => finish(() => (inUse ? ask(null) : save(host, true, port))),
      (reason: unknown) => finish(() => ask(errorText(reason))),
    );
  };

  return {
    hosts,
    error,
    checking,
    taken,
    toggle: (entry: SshTunnelHost, on: boolean, port: number | null) =>
      on && port !== null ? switchOn(entry.host, port) : on ? undefined : switchOff(entry.host, port),
    setPort: (entry: SshTunnelHost, port: number | null) => {
      if (port === entry.remotePort) return;
      if (entry.enabled && port !== null) switchOn(entry.host, port);
      else switchOff(entry.host, port);
    },
    answer: (question: TakenPort, yes: boolean) => {
      supersede(question.host);
      save(question.host, yes, question.port);
    },
  };
}
