import assert from "node:assert/strict";
import { test } from "node:test";
import {
  buildDemoDiagnosticsInput,
  buildDiagnosticsInputForComputer,
  extractDesktopVersion,
  formatDiagnosticsReport,
  sanitizeDiagnosticText,
} from "../../../src/mobile/src/core/diagnosticsReport.ts";

test("sanitizeDiagnosticText strips IPs, domains, URLs, tokens, pairing keys, computer names, and path usernames", () => {
  const secretSamples = [
    "192.168.1.42",
    "100.64.0.19",
    "127.0.0.1",
    "2001:db8::1",
    "fe80::1a2b:3c4d:5e6f:7890",
    "relay.my-private-box.example.com",
    "studio-mac.tail1234.ts.net",
    "office-pc.local",
    "fuyu.ing",
    "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
    "fuyu-pair:eyJ2IjoxLCJ0b2tlbiI6InNlY3JldC1wYWlyLXRva2VuIn0",
    "super-secret-access-code-998877",
    "dGhpcy1pcy1hLXBhaXJpbmcta2V5LWV4YW1wbGUtMTIzNDU=",
    "room-9f8e7d6c5b4a3210",
    "Studio-MacBook-Pro",
    "张伟的工作电脑",
    "alice_dev",
    "bob.smith",
    "charlie_win",
    "alice@example.org",
  ];

  const dirty = [
    "failed connecting to ws://192.168.1.42:47899/ws and wss://relay.my-private-box.example.com:8787/ws?token=super-secret-access-code-998877",
    "tailscale 100.64.0.19:9000 local 127.0.0.1 ipv6 [2001:db8::1]:443 fe80::1a2b:3c4d:5e6f:7890",
    "hosts studio-mac.tail1234.ts.net office-pc.local https://fuyu.ing/privacy",
    "auth Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
    "pair fuyu-pair:eyJ2IjoxLCJ0b2tlbiI6InNlY3JldC1wYWlyLXRva2VuIn0",
    "pairingKey=dGhpcy1pcy1hLXBhaXJpbmcta2V5LWV4YW1wbGUtMTIzNDU= accessCode:super-secret-access-code-998877 room-9f8e7d6c5b4a3210",
    "desktop Studio-MacBook-Pro and 张伟的工作电脑 owned by alice@example.org",
    "paths /Users/alice_dev/Desktop/Fuyu /home/bob.smith/.config/fuyu C:\\Users\\charlie_win\\AppData\\Local\\Fuyu",
    "keep code RELAY_ACCESS_CODE_INVALID and time 2026-12-15T19:45:02Z and version 0.22.0 and latency 18 ms",
  ].join("\n");

  const cleaned = sanitizeDiagnosticText(dirty, ["Studio-MacBook-Pro", "张伟的工作电脑"]);
  for (const secret of secretSamples) {
    assert.equal(cleaned.includes(secret), false, `expected secret to be redacted: ${secret}\noutput:\n${cleaned}`);
  }
  assert.match(cleaned, /RELAY_ACCESS_CODE_INVALID/);
  assert.match(cleaned, /2026-12-15T19:45:02Z/);
  assert.match(cleaned, /0\.22\.0/);
  assert.match(cleaned, /18 ms/);
});

test("formatDiagnosticsReport outputs required fields and never leaks sensitive values", () => {
  const report = formatDiagnosticsReport({
    state: "online",
    link: "relay",
    linkMode: "selfHost",
    latencyMs: 84,
    protocolVersion: 1,
    appVersion: "0.2.1",
    desktopVersion: "0.19.0",
    platform: "ios",
    knownNames: ["My Secret Mac", "My iPhone"],
    recentErrors: [
      { code: "TIMEOUT", at: Date.UTC(2026, 11, 15, 19, 30, 0) },
      { code: "ws://10.0.0.5:47899 token=abc123secret456789 /Users/tixxin/repo My Secret Mac", at: Date.UTC(2026, 11, 15, 19, 35, 12) },
    ],
  });

  assert.match(report, /Connection: online \(Relay\)/);
  assert.match(report, /Latency: 84 ms/);
  assert.match(report, /Protocol: 1/);
  assert.match(report, /App version: 0\.2\.1 \(ios\)/);
  assert.match(report, /Desktop version: 0\.19\.0/);
  assert.match(report, /2026-12-15T19:30:00Z TIMEOUT/);
  assert.match(report, /2026-12-15T19:35:12Z/);
  assert.equal(report.includes("10.0.0.5"), false);
  assert.equal(report.includes("abc123secret456789"), false);
  assert.equal(report.includes("tixxin"), false);
  assert.equal(report.includes("My Secret Mac"), false);
  assert.equal(report.includes("My iPhone"), false);
});

test("formatDiagnosticsReport handles old desktops without desktop version and demo mode sample data", () => {
  assert.deepEqual(extractDesktopVersion({ name: "Old PC", protocol: 1 }), { protocolVersion: 1, desktopVersion: null });
  assert.deepEqual(extractDesktopVersion({ protocol: 2, desktopVersion: "1.4.0" }), { protocolVersion: 2, desktopVersion: "1.4.0" });
  assert.deepEqual(extractDesktopVersion({ protocol: 1, version: "0.22.0" }), { protocolVersion: 1, desktopVersion: "0.22.0" });
  assert.deepEqual(extractDesktopVersion(null), { protocolVersion: null, desktopVersion: null });

  const oldDesktopReport = formatDiagnosticsReport({
    state: "online",
    link: "lan",
    linkMode: "auto",
    latencyMs: 12,
    protocolVersion: 1,
    appVersion: "0.1.0",
    desktopVersion: null,
    recentErrors: [],
  });
  assert.match(oldDesktopReport, /Connection: online \(LAN\)/);
  assert.match(oldDesktopReport, /Desktop version: unknown/);
  assert.match(oldDesktopReport, /Recent errors: none/);

  const demoInput = buildDemoDiagnosticsInput("0.1.0", "ios", Date.UTC(2026, 11, 15, 12, 0, 0));
  const demoReport = formatDiagnosticsReport(demoInput);
  assert.match(demoReport, /Mode: demo/);
  assert.match(demoReport, /Connection: online \(LAN\)/);
  assert.match(demoReport, /Latency: 6 ms/);
  assert.match(demoReport, /Desktop version: 0\.0\.0-demo/);
  assert.match(demoReport, /2026-12-15T11:50:00Z TIMEOUT/);
});

test("DiagnosticErrorLog caps history, sanitizes codes, and isolates demo mode", async () => {
  const { setDemoMode } = await import("../../../src/mobile/src/core/demoGuard.ts");
  const { DiagnosticErrorLog } = await import("../../../src/mobile/src/core/diagnosticErrors.ts");

  setDemoMode(false);
  const log = new DiagnosticErrorLog();
  for (let i = 0; i < 12; i += 1) {
    log.record(`ERR_${i}`, 1000 + i * 1000);
  }
  assert.equal(log.snapshot().length, 10);
  assert.equal(log.snapshot()[0].code, "ERR_2");
  assert.equal(log.snapshot()[9].code, "ERR_11");

  log.record("failed ws://192.168.1.9:47899 /Users/alice/work", 20000);
  const last = log.snapshot()[log.snapshot().length - 1];
  assert.equal(last.code.includes("192.168.1.9"), false);
  assert.equal(last.code.includes("alice"), false);

  setDemoMode(true);
  assert.deepEqual(log.snapshot(), []);
  log.record("DEMO_ERR", 30000);
  log.clear();

  setDemoMode(false);
  assert.equal(log.snapshot().length, 10);
  assert.equal(log.snapshot().some((entry) => entry.code === "DEMO_ERR"), false);
  log.clear();
  assert.deepEqual(log.snapshot(), []);
});

test("buildDiagnosticsInputForComputer follows focused computer and redacts all paired computer names", () => {
  const computers = [
    { id: "desk-a", state: "online", link: "lan", latencyMs: 14, error: null, paired: { desktop: { name: "Office Mac Studio" } } },
    { id: "desk-b", state: "offline", link: null, latencyMs: null, error: "NO_LINK", paired: { desktop: { name: "Home Gaming PC" } } },
  ];
  const baseSnap = {
    state: "online",
    link: "lan",
    latencyMs: 14,
    error: null,
    deviceName: "My Pocket Phone",
    linkSettings: { mode: "auto" },
    computers,
  };

  const reportA = formatDiagnosticsReport(buildDiagnosticsInputForComputer({
    snap: { ...baseSnap, focusId: "desk-a" },
    about: { protocol: 1, desktopVersion: "0.3.18" },
    recentErrors: [],
    appVersion: "0.2.0",
    platform: "ios",
  }));
  assert.match(reportA, /Connection: online \(LAN\)/);
  assert.match(reportA, /Latency: 14 ms/);
  assert.match(reportA, /Desktop version: 0\.3\.18/);

  const reportB = formatDiagnosticsReport(buildDiagnosticsInputForComputer({
    snap: { ...baseSnap, focusId: "desk-b", state: "offline", link: null, latencyMs: null, error: "NO_LINK" },
    about: null,
    recentErrors: [{ code: "Office Mac Studio failed talking to Home Gaming PC", at: Date.UTC(2026, 11, 15, 20, 0, 0) }],
    appVersion: "0.2.0",
    platform: "ios",
  }));
  assert.match(reportB, /Connection: offline/);
  assert.match(reportB, /Latency: unknown/);
  assert.match(reportB, /Desktop version: unknown/);
  assert.equal(reportB.includes("Office Mac Studio"), false);
  assert.equal(reportB.includes("Home Gaming PC"), false);
  assert.equal(reportB.includes("My Pocket Phone"), false);
});
