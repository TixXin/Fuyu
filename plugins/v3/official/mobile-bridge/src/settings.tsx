import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { hostedAvailable } from "../../../../../packages/mobile-client/src/hostedRelay.mjs";
import { DEFAULT_CONFIG, METHODS, TOPICS, type BridgeConfig, type BridgeState, type DeviceView } from "./model.ts";
import { encodeQr, qrPath } from "./qr.ts";
import { relayLine, relayNeedsAttention, TEXT, type Copy } from "./text.ts";
import "./styles.css";

const INITIAL: BridgeState = {
  config: DEFAULT_CONFIG,
  running: false,
  error: null,
  port: null,
  endpoints: { lan: [], tailscale: [] },
  relay: null,
  devices: [],
  pairing: null,
  pairRequest: null,
  discovering: false,
  fingerprint: null,
  hasAccessCode: false,
  push: { gateway: false, registered: 0 },
  keepAwakeBlocked: false,
  updatedAt: 0,
};

const QUIET = 4;

function errorText(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

function Group({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="fuyu-mobile-bridge__group">
      <h3 className="fuyu-mobile-bridge__title">{title}</h3>
      {hint && <p className="fuyu-mobile-bridge__hint">{hint}</p>}
      {children}
    </div>
  );
}

function Check({ label, checked, onChange, disabled, hint }: { label: string; checked: boolean; onChange: (on: boolean) => void; disabled?: boolean; hint?: string }) {
  return (
    <div className="fuyu-mobile-bridge__stack">
      <label className="fuyu-mobile-bridge__check">
        <input type="checkbox" checked={checked} disabled={disabled} onChange={(event) => onChange(event.target.checked)} />
        <span>{label}</span>
      </label>
      {hint && <p className="fuyu-mobile-bridge__hint fuyu-mobile-bridge__indent">{hint}</p>}
    </div>
  );
}

function Field({ label, value, placeholder, type = "text", onCommit }: { label: string; value: string; placeholder?: string; type?: string; onCommit: (value: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (draft !== value) onCommit(draft);
  };
  return (
    <label className="fuyu-mobile-bridge__row">
      <span className="fuyu-mobile-bridge__label">{label}</span>
      <input
        className="fuyu-mobile-bridge__input"
        type={type}
        value={draft}
        placeholder={placeholder}
        spellCheck={false}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit();
        }}
      />
    </label>
  );
}

function QrCode({ code }: { code: string }) {
  const matrix = useMemo(() => encodeQr(code), [code]);
  const span = matrix.size + QUIET * 2;
  return (
    <svg className="fuyu-mobile-bridge__qr" viewBox={`0 0 ${span} ${span}`} role="img" aria-label="QR" shapeRendering="crispEdges">
      <rect className="fuyu-mobile-bridge__qr-bg" width={span} height={span} />
      <path className="fuyu-mobile-bridge__qr-fg" d={qrPath(matrix, QUIET)} />
    </svg>
  );
}

function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return undefined;
    // eslint-disable-next-line fuyu/no-unmanaged-timer -- window code has no ctx timers; the countdown only runs while a pairing code is shown
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [active]);
  return now;
}

function when(ms: number, locale: string): string {
  try {
    return new Intl.DateTimeFormat(locale, { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" }).format(ms);
  } catch {
    return new Date(ms).toLocaleString();
  }
}

function shortDeviceTag(id: string): string {
  const clean = id.replace(/[^A-Za-z0-9]/g, "");
  return (clean.slice(-6) || id.slice(-6)).toUpperCase();
}

function DeviceRow({ device, copy, locale, onRevoke }: { device: DeviceView; copy: Copy; locale: string; onRevoke: () => void }) {
  const link = device.link ?? "offline";
  const former = device.pairedName && device.pairedName !== device.name
    ? device.pairedName
    : device.previousName && device.previousName !== device.name
      ? device.previousName
      : null;
  const previous = device.previousName && device.previousName !== device.name ? device.previousName : undefined;
  return (
    <li className="fuyu-mobile-bridge__device">
      <div className="fuyu-mobile-bridge__device-main">
        <span className="fuyu-mobile-bridge__device-name" title={`${device.name} (#${shortDeviceTag(device.id)})`}>
          {device.name} <code className="fuyu-mobile-bridge__code">#{shortDeviceTag(device.id)}</code>
        </span>
        {former && <span className="fuyu-mobile-bridge__hint">{copy.deviceRenamed(former, previous)}</span>}
        <span className="fuyu-mobile-bridge__hint">{copy.lastSeen(when(device.lastSeenAt, locale))}</span>
      </div>
      <span className={device.link ? "fuyu-mobile-bridge__badge is-live" : "fuyu-mobile-bridge__badge"}>{copy.links[link]}</span>
      <button type="button" className="fuyu-mobile-bridge__button is-danger" onClick={onRevoke}>
        {copy.revoke}
      </button>
    </li>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function MobileBridgeSection() {
    const locale = useSyncExternalStore(onLocaleChange, currentLocale);
    const copy = TEXT[locale];
    const [state, setState] = useState<BridgeState>(INITIAL);
    const [error, setError] = useState<string | null>(null);
    const [copied, setCopied] = useState(false);
    const [accessDraft, setAccessDraft] = useState("");
    const now = useNow(Boolean(state.pairing));

    const take = useCallback((next: BridgeState) => {
      setState((prev) => (next.updatedAt >= prev.updatedAt ? next : prev));
    }, []);

    const call = useCallback(
      (method: string, params?: unknown) => {
        setError(null);
        return ctx.host.call<BridgeState>(method, params).then(take, (reason: unknown) => setError(errorText(reason)));
      },
      [take],
    );

    useEffect(() => {
      const off = ctx.host.on(TOPICS.state, take);
      void call(METHODS.state);
      return () => {
        void off();
      };
    }, [take, call]);

    const patch = (next: Partial<BridgeConfig>) => {
      setState((prev) => ({ ...prev, config: { ...prev.config, ...next } }));
      void call(METHODS.setConfig, next);
    };

    const { config, pairing } = state;
    const loaded = state.updatedAt > 0;
    const remaining = pairing ? Math.max(0, Math.round((pairing.expiresAt - now) / 1000)) : 0;
    const status = state.error ? copy.errors[state.error] ?? copy.errors.START_FAILED : state.running ? copy.statusOn(state.port) : copy.statusOff;
    const addresses = [...state.endpoints.lan, ...state.endpoints.tailscale];

    const copyCode = () => {
      if (!pairing) return;
      void navigator.clipboard?.writeText(pairing.code).then(() => setCopied(true), () => setCopied(false));
    };

    return (
      <section className="fuyu-mobile-bridge">
        <Group title={copy.bridgeTitle} hint={copy.bridgeHint}>
          <Check label={copy.enabled} checked={loaded && config.enabled} disabled={!loaded} onChange={(enabled) => patch({ enabled })} />
          <p className={state.error ? "fuyu-mobile-bridge__status is-error" : "fuyu-mobile-bridge__status"}>{status}</p>
          <Field label={copy.desktopName} value={config.desktopName} placeholder={copy.desktopNamePlaceholder} onCommit={(desktopName) => patch({ desktopName })} />
        </Group>

        <Group title={copy.pairTitle} hint={copy.pairHint}>
          {!state.running && <p className="fuyu-mobile-bridge__hint">{copy.pairNeedsOn}</p>}
          {state.pairRequest && (
            <div className="fuyu-mobile-bridge__stack" role="alert">
              <span className="fuyu-mobile-bridge__label">{copy.requestTitle(state.pairRequest.name)}</span>
              <span className="fuyu-mobile-bridge__hint">{copy.requestBody(state.pairRequest.code)}</span>
              <div className="fuyu-mobile-bridge__actions">
                <button type="button" className="fuyu-mobile-bridge__button" onClick={() => void call(METHODS.answerPairRequest, { allow: true })}>
                  {copy.requestAllow}
                </button>
                <button type="button" className="fuyu-mobile-bridge__button" onClick={() => void call(METHODS.answerPairRequest, { allow: false })}>
                  {copy.requestDeny}
                </button>
              </div>
            </div>
          )}
          {pairing && remaining > 0 ? (
            <div className="fuyu-mobile-bridge__pair">
              <QrCode code={pairing.code} />
              <div className="fuyu-mobile-bridge__stack">
                <span className="fuyu-mobile-bridge__status">{copy.pairExpires(remaining)}</span>
                <div className="fuyu-mobile-bridge__actions">
                  <button type="button" className="fuyu-mobile-bridge__button" onClick={copyCode}>
                    {copied ? copy.pairCopied : copy.pairCopy}
                  </button>
                  <button type="button" className="fuyu-mobile-bridge__button" onClick={() => void call(METHODS.cancelPairing)}>
                    {copy.pairCancel}
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <div className="fuyu-mobile-bridge__actions">
              <button type="button" className="fuyu-mobile-bridge__button is-primary" disabled={!state.running} onClick={() => {
                setCopied(false);
                void call(METHODS.startPairing);
              }}>
                {copy.pairStart}
              </button>
            </div>
          )}
          {state.fingerprint && (
            <p className="fuyu-mobile-bridge__hint">
              {copy.fingerprint} <code className="fuyu-mobile-bridge__code">{state.fingerprint}</code>
            </p>
          )}
        </Group>

        <Group title={copy.devicesTitle}>
          {state.devices.length === 0 ? (
            <p className="fuyu-mobile-bridge__hint">{copy.devicesEmpty}</p>
          ) : (
            <ul className="fuyu-mobile-bridge__devices">
              {state.devices.map((device) => (
                <DeviceRow key={device.id} device={device} copy={copy} locale={locale} onRevoke={() => void call(METHODS.revoke, { id: device.id })} />
              ))}
            </ul>
          )}
        </Group>

        <Group title={copy.linkTitle}>
          <Check label={copy.direct} hint={copy.directHint} checked={config.lan} onChange={(lan) => patch({ lan })} />
          {config.lan && <Check label={copy.discoverable} hint={config.discoverable ? `${copy.discoverableHint} ${copy.discoverableRisk}` : copy.discoverableHint} checked={config.discoverable} onChange={(discoverable) => patch({ discoverable })} />}
          {config.lan && <Field label={copy.port} type="number" value={String(config.port)} onCommit={(port) => patch({ port: Number(port) })} />}
          {config.lan && state.running && (
            <p className="fuyu-mobile-bridge__hint fuyu-mobile-bridge__wrap">{addresses.length ? `${copy.addresses}: ${addresses.join(" · ")}` : copy.noAddresses}</p>
          )}
          <div className="fuyu-mobile-bridge__row">
            <span className="fuyu-mobile-bridge__label">{copy.relayMode}</span>
            <div className="fuyu-mobile-bridge__seg" role="radiogroup" aria-label={copy.relayMode}>
              {(hostedAvailable() ? ([["off", copy.relayOff], ["hosted", copy.relayHosted], ["custom", copy.relayCustom]] as const) : ([["off", copy.relayOff], ["custom", copy.relayCustom]] as const)).map(([mode, caption]) => (
                <button key={mode} type="button" role="radio" aria-checked={config.relayMode === mode} className={config.relayMode === mode ? "fuyu-mobile-bridge__seg-item is-on" : "fuyu-mobile-bridge__seg-item"} onClick={() => patch({ relayMode: mode })}>
                  {caption}
                </button>
              ))}
            </div>
          </div>
          {config.relayMode === "hosted" && hostedAvailable() && (
            <>
              <p className="fuyu-mobile-bridge__hint">{copy.relayHostedHint}</p>
              {state.relay && <p className={relayNeedsAttention(state.relay) ? "fuyu-mobile-bridge__status is-error" : "fuyu-mobile-bridge__status"}>{relayLine(copy, state.relay)}</p>}
            </>
          )}
          {config.relayMode === "custom" && (
            <>
              <Field label={copy.relayUrl} value={config.relayUrl} placeholder="wss://relay.example.com/ws" onCommit={(relayUrl) => patch({ relayUrl })} />
              <p className="fuyu-mobile-bridge__hint">{copy.relayUrlHint}</p>
              <div className="fuyu-mobile-bridge__row">
                <span className="fuyu-mobile-bridge__label">{copy.accessCode}{state.hasAccessCode ? ` · ${copy.accessCodeSet}` : ""}</span>
                <div className="fuyu-mobile-bridge__actions">
                  <input className="fuyu-mobile-bridge__input" type="password" value={accessDraft} autoComplete="off" onChange={(event) => setAccessDraft(event.target.value)} />
                  <button type="button" className="fuyu-mobile-bridge__button" disabled={!accessDraft} onClick={() => void call(METHODS.setAccessCode, { value: accessDraft }).then(() => setAccessDraft(""))}>
                    {copy.accessCodeSave}
                  </button>
                  {state.hasAccessCode && (
                    <button type="button" className="fuyu-mobile-bridge__button" onClick={() => void call(METHODS.setAccessCode, { value: "" })}>
                      {copy.accessCodeClear}
                    </button>
                  )}
                </div>
              </div>
              {state.relay && <p className={relayNeedsAttention(state.relay) ? "fuyu-mobile-bridge__status is-error" : "fuyu-mobile-bridge__status"}>{relayLine(copy, state.relay)}</p>}
            </>
          )}
        </Group>

        <Group title={copy.pushTitle}>
          {hostedAvailable() && (
            <div className="fuyu-mobile-bridge__row">
              <span className="fuyu-mobile-bridge__label">{copy.pushMode}</span>
              <div className="fuyu-mobile-bridge__seg" role="radiogroup" aria-label={copy.pushMode}>
                {([["off", copy.pushModeOff], ["hosted", copy.pushModeHosted], ["custom", copy.pushModeCustom]] as const).map(([mode, caption]) => (
                  <button key={mode} type="button" role="radio" aria-checked={config.pushMode === mode} className={config.pushMode === mode ? "fuyu-mobile-bridge__seg-item is-on" : "fuyu-mobile-bridge__seg-item"} onClick={() => patch({ pushMode: mode })}>
                    {caption}
                  </button>
                ))}
              </div>
            </div>
          )}
          {config.pushMode === "hosted" && hostedAvailable() && <p className="fuyu-mobile-bridge__hint">{copy.pushHostedHint}</p>}
          {(config.pushMode === "custom" || !hostedAvailable()) && <Field label={copy.pushGateway} value={config.pushGatewayUrl} placeholder="https://relay.example.com" onCommit={(pushGatewayUrl) => patch({ pushGatewayUrl })} />}
          <p className="fuyu-mobile-bridge__hint">{state.push.gateway ? copy.pushOn(state.push.registered) : copy.pushOff}</p>
        </Group>

        <Group title={copy.safetyTitle}>
          <Check label={copy.allowControl} hint={copy.allowControlHint} checked={loaded && config.allowDesktopControl} disabled={!loaded} onChange={(allowDesktopControl) => patch({ allowDesktopControl })} />
          <Check label={copy.keepAwake} hint={copy.keepAwakeHint} checked={loaded && config.keepAwake} disabled={!loaded} onChange={(keepAwake) => patch({ keepAwake })} />
          {loaded && config.keepAwake && state.keepAwakeBlocked && <p className="fuyu-mobile-bridge__status is-error fuyu-mobile-bridge__indent">{copy.keepAwakeBlocked}</p>}
        </Group>

        {error && <p className="fuyu-mobile-bridge__status is-error">{error}</p>}
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", {
    id: "@fuyu/mobile-bridge",
    category: "pluginsV3",
    component: MobileBridgeSection,
  });
}
