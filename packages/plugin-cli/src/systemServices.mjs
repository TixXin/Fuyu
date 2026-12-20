const SYSTEM_SERVICES = [
  {
    service: "selection/v1",
    symbol: "selectionV1",
    code: "selection",
    read: "selection:read",
    readLabel: "read the selected text",
  },
  {
    service: "windows.manage/v1",
    symbol: "windowsManageV1",
    code: "windows-manage",
    read: "windows:read",
    readLabel: "list other apps' windows",
    write: { permission: "windows:write", pattern: /\.\s*(?:focus|move|resize|minimize|snap)\s*\(/, label: "move, resize, focus or snap windows" },
  },
  {
    service: "notifications/v1",
    symbol: "notificationsV1",
    code: "notifications",
    read: "notifications:show",
    readLabel: "show system notifications",
  },
  {
    service: "capture/v1",
    symbol: "captureV1",
    code: "capture",
    read: "capture:screen",
    readLabel: "capture displays or window geometry",
  },
  {
    service: "ocr/v1",
    symbol: "ocrV1",
    code: "ocr",
    read: "ocr:read",
    readLabel: "recognize text or QR codes from images",
  },
  {
    service: "drag/v1",
    symbol: "dragV1",
    code: "drag",
    read: "drag:files",
    readLabel: "start native OS file drags",
  },
  {
    service: "biometrics/v1",
    symbol: "biometricsV1",
    code: "biometrics",
    read: "biometrics:authenticate",
    readLabel: "prompt for native biometric verification",
  },
  {
    service: "fuyu.desktop-widgets/v1",
    symbols: ["desktopWidgetsV1", "fuyuDesktopWidgetsV1"],
    code: "desktop-widgets",
    read: null,
  },
  {
    service: "agents.transcript/v1",
    symbol: "agentsTranscriptV1",
    code: "agents-transcript",
    read: "agents:transcript",
    readLabel: "read AI agent conversations",
  },
];

export const SYSTEM_SERVICE_NAMES = Object.freeze(SYSTEM_SERVICES.map((entry) => entry.service));

const escape = (text) => text.replace(/[.*+?^${}()|[\]\\/]/g, "\\$&");

export function checkSystemServices({ app, appKey, inject, permissions, sources }) {
  const errors = [];
  const warnings = [];
  const replaces = Array.isArray(app.replaces) ? app.replaces : [];
  replaces.forEach((name, index) => {
    if (SYSTEM_SERVICE_NAMES.includes(name)) {
      errors.push({ path: `${appKey}.replaces[${index}]`, code: "non-replaceable", message: `"${name}" cannot be replaced by a third-party plugin` });
    }
  });
  for (const entry of SYSTEM_SERVICES) {
    const symbols = Array.isArray(entry.symbols) ? entry.symbols : [entry.symbol];
    const symbolPattern = symbols.map((sym) => `\\b${escape(sym)}\\b`).join("|");
    const uses = new RegExp(`${symbolPattern}|["']${escape(entry.service)}["']`).test(sources);
    const injects = inject.includes(entry.service);
    if (uses && !injects) {
      errors.push({
        path: `${appKey}.inject`,
        code: `${entry.code}-inject`,
        message: `code uses ${entry.service}: add "${entry.service}" to ${appKey}.inject.required or ${appKey}.inject.optional`,
      });
    }
    if (entry.read && (uses || injects) && !permissions.includes(entry.read)) {
      errors.push({
        path: `${appKey}.permissions`,
        code: `${entry.code}-permission`,
        message: `using ${entry.service} to ${entry.readLabel} requires "${entry.read}" in ${appKey}.permissions`,
      });
    }
    if (uses && entry.write && entry.write.pattern.test(sources) && !permissions.includes(entry.write.permission)) {
      warnings.push({
        path: `${appKey}.permissions`,
        code: `${entry.code}-write-permission`,
        message: `code may ${entry.write.label} via ${entry.service}: add "${entry.write.permission}" to ${appKey}.permissions`,
      });
    }
  }
  if (/\baboveFullscreen\s*:\s*true\b/.test(sources) && !permissions.includes("windows:above-fullscreen")) {
    errors.push({
      path: `${appKey}.permissions`,
      code: "windows-above-fullscreen-permission",
      message: `using aboveFullscreen in ctx.windows requires "windows:above-fullscreen" in ${appKey}.permissions`,
    });
  }
  return { errors, warnings };
}
