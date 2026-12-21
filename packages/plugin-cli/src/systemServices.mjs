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
    providable: true,
  },
  {
    service: "desktop.canvas/v1",
    symbol: "desktopCanvasV1",
    code: "desktop-canvas",
    read: null,
  },
  {
    service: "settings.kv/v1",
    symbol: "settingsKvV1",
    code: "settings-kv",
    read: "settings:desktop-widgets",
    readLabel: "read or update exposed settings.json keys",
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
  const provides = Array.isArray(app.provides) ? app.provides : [];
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
    const selfProvides = Boolean(entry.providable) && provides.includes(entry.service);
    if (uses && !injects && !selfProvides) {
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
  const usesCanvasRef = /\bdesktopCanvasV1\b|["']desktop\.canvas\/v1["']/.test(sources);
  const usesCanvas = usesCanvasRef || inject.includes("desktop.canvas/v1");
  if (usesCanvas) {
    if (!permissions.includes("desktop:bounds") && !permissions.includes("desktop:layout") && !permissions.includes("desktop:media")) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "desktop-canvas-permission",
        message: `using desktop.canvas/v1 requires at least one of "desktop:bounds", "desktop:layout", or "desktop:media" in ${appKey}.permissions`,
      });
    }
    if (
      usesCanvasRef &&
      /\.\s*displays\s*\(/.test(sources) &&
      ((!permissions.includes("desktop:bounds") && !permissions.includes("desktop:layout")) ||
        !permissions.includes("system:read"))
    ) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "desktop-canvas-bounds-permission",
        message: `calling displays() on desktop.canvas/v1 requires "system:read" together with "desktop:bounds" or "desktop:layout" in ${appKey}.permissions`,
      });
    }
    if (
      usesCanvasRef &&
      (/\.\s*(?:state|syncOwnedWidgets|ensureAddGrant)\s*\(/.test(sources) || /["']grantDecision["']/.test(sources)) &&
      !permissions.includes("desktop:layout")
    ) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "desktop-canvas-layout-permission",
        message: `calling state, syncOwnedWidgets, ensureAddGrant or subscribing to grantDecision on desktop.canvas/v1 requires "desktop:layout" in ${appKey}.permissions`,
      });
    }
    if (usesCanvasRef && /\.\s*(?:pickMedia|listMedia|removeMedia)\s*\(/.test(sources) && !permissions.includes("desktop:media")) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "desktop-canvas-media-permission",
        message: `calling pickMedia, listMedia or removeMedia on desktop.canvas/v1 requires "desktop:media" in ${appKey}.permissions`,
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
  const usesSurfaceRef = /\bislandSurfaceV1\b|["']island\.surface\/v1["']/.test(sources);
  const usesSurface = usesSurfaceRef || inject.includes("island.surface/v1");
  const slots = Array.isArray(app.slots) ? app.slots : [];
  if (usesSurfaceRef && !inject.includes("island.surface/v1")) {
    errors.push({
      path: `${appKey}.inject`,
      code: "island-surface-inject",
      message: `code uses island.surface/v1: add "island.surface/v1" to ${appKey}.inject.required or ${appKey}.inject.optional`,
    });
  }
  if (usesSurface) {
    const wantsElevated =
      /\b(?:lane|level)\s*:\s*["']elevated["']/.test(sources) ||
      /\bsetLine\s*\([^)]*\b(?:drop|always)\s*:\s*true\b/s.test(sources);
    if (wantsElevated && !permissions.includes("island:surface-elevated")) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "island-surface-elevated-permission",
        message: `using elevated island.surface/v1 placement (lane/level "elevated", drop or always) requires "island:surface-elevated" in ${appKey}.permissions`,
      });
    }
    if (
      /\bsetHoverCard\s*\([^)]*\burgent\s*:\s*true\b/s.test(sources) &&
      !permissions.includes("island:surface-elevated")
    ) {
      warnings.push({
        path: `${appKey}.permissions`,
        code: "island-surface-urgent-card-permission",
        message: `setHoverCard({ urgent: true }) only marks the card urgent when "island:surface-elevated" is declared in ${appKey}.permissions; otherwise it is shown as a normal card`,
      });
    }
    if (/\brequestReveal\s*\([^)]*\bforce\s*:\s*true\b/s.test(sources) && !permissions.includes("island:surface-force-reveal")) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "island-surface-force-reveal-permission",
        message: `using requestReveal({ force: true }) on island.surface/v1 requires "island:surface-force-reveal" in ${appKey}.permissions`,
      });
    }
    if (/\brequestPage\s*\([^)]*\burgent\s*:\s*true\b/s.test(sources) && !permissions.includes("island:surface-urgent-page")) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "island-surface-urgent-page-permission",
        message: `using requestPage({ urgent: true }) on island.surface/v1 requires "island:surface-urgent-page" in ${appKey}.permissions`,
      });
    }
    const callsSurfaceStatus =
      /\.\s*setStatus\s*\(/.test(sources) || /\bsetStatus\s*\(\s*\{[^)]*\bstate\s*:/s.test(sources);
    if (callsSurfaceStatus && !permissions.includes("island:surface-status")) {
      errors.push({
        path: `${appKey}.permissions`,
        code: "island-surface-status-permission",
        message: `using setStatus() on island.surface/v1 requires "island:surface-status" in ${appKey}.permissions`,
      });
    }
    if (
      callsSurfaceStatus &&
      /\bsetStatus\s*\([^)]*\bblink\s*:\s*true\b/s.test(sources) &&
      !permissions.includes("island:surface-elevated")
    ) {
      warnings.push({
        path: `${appKey}.permissions`,
        code: "island-surface-status-blink-permission",
        message: `setStatus({ blink: true }) only blinks when "island:surface-elevated" is declared in ${appKey}.permissions and enabled by the user; otherwise the status light stays steady`,
      });
    }
    if (/\bsetBadge\s*\(/.test(sources) && !slots.includes("island.page/v1")) {
      errors.push({
        path: `${appKey}.slots`,
        code: "island-surface-badge-slot",
        message: `using setBadge on island.surface/v1 requires declaring "island.page/v1" in ${appKey}.slots (only a plugin's own island pages may be badged)`,
      });
    }
    if (/\bsetTint\s*\([^)]*\b(?:className|classNames|vars|style|css|variables)\s*:/s.test(sources)) {
      errors.push({
        path: `${appKey}.inject`,
        code: "island-surface-tint-css",
        message: "setTint on island.surface/v1 only accepts a single hex color and optional strength; raw CSS classes and variables are forbidden",
      });
    }
  }
  return { errors, warnings };
}
