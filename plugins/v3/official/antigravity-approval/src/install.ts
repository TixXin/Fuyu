import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { NONCE_HEADER, REPLY_LABEL, REQUEST_LABEL, SIGNATURE_HEADER } from "./hookAuth.ts";
import { WATCHED_TOOL } from "./policy.ts";

export const PLUGIN_DIR_NAME = "fuyu-antigravity-approval";
export const HOOK_TIMEOUT_SECONDS = 150;
export const RELAY_WAIT_MS = 145_000;
export const MAX_INPUT_BYTES = 16 * 1024 * 1024;
const TOO_LONG = JSON.stringify({ decision: "deny", reason: "Not run: this command is too long for Fuyu to show for approval." });

export interface Layout {
  gemini: string;
  dir: string;
  relay: string;
  target: string;
}

export function layoutOf(home: string): Layout {
  const gemini = join(home, ".gemini");
  const dir = join(gemini, "config", "plugins", PLUGIN_DIR_NAME);
  return { gemini, dir, relay: join(dir, "relay.mjs"), target: join(dir, "relay.json") };
}

export function relaySource(): string {
  return [
    'import { createHash, createHmac, randomBytes, timingSafeEqual } from "node:crypto";',
    'import { readFileSync } from "node:fs";',
    'import { request } from "node:http";',
    'import { dirname, join } from "node:path";',
    'import { fileURLToPath } from "node:url";',
    'const digest = (value) => createHash("sha256").update(value).digest("hex");',
    'const sign = (key, lines) => createHmac("sha256", key).update(lines.join("\\n")).digest("hex");',
    'const same = (given, expected) => { const left = Buffer.from(String(given)); const right = Buffer.from(expected); return left.length === right.length && timingSafeEqual(left, right); };',
    'let finished = false;',
    'const done = (text) => { if (finished) return; finished = true; if (!text) { process.exit(0); return; } process.stdout.write(text, () => process.exit(0)); };',
    'const fallback = () => done("");',
    `const guard = setTimeout(fallback, ${RELAY_WAIT_MS + 2_000});`,
    'guard.unref?.();',
    'let input = "";',
    'process.stdin.setEncoding("utf8");',
    'process.stdin.on("data", (chunk) => { input += chunk; });',
    'process.stdin.on("error", fallback);',
    'process.stdin.on("end", () => {',
    `  if (Buffer.byteLength(input) > ${MAX_INPUT_BYTES}) return done(${JSON.stringify(TOO_LONG)});`,
    '  let target;',
    '  const here = dirname(fileURLToPath(import.meta.url));',
    '  try { target = JSON.parse(readFileSync(join(here, "relay.json"), "utf8")); } catch { return fallback(); }',
    '  if (!Number.isInteger(target?.port) || typeof target?.key !== "string") return fallback();',
    '  const nonce = randomBytes(16).toString("hex");',
    `  const headers = { "content-type": "application/json", "${NONCE_HEADER}": nonce, "${SIGNATURE_HEADER}": sign(target.key, ["${REQUEST_LABEL}", nonce, digest(input)]) };`,
    `  const options = { host: "127.0.0.1", port: target.port, path: "/pre-tool-use", method: "POST", timeout: ${RELAY_WAIT_MS}, headers };`,
    "  const req = request(options, (res) => {",
    '    let body = "";',
    '    res.setEncoding("utf8");',
    '    res.on("data", (chunk) => { body += chunk; });',
    '    res.on("end", () => {',
    '      if (!body.trim()) return fallback();',
    `      if (!same(res.headers["${SIGNATURE_HEADER}"], sign(target.key, ["${REPLY_LABEL}", nonce, digest(input), digest(body)]))) return fallback();`,
    '      try {',
    '        const parsed = JSON.parse(body);',
    '        if (parsed && typeof parsed === "object" && typeof parsed.decision === "string") done(body);',
    '        else fallback();',
    '      } catch {',
    '        fallback();',
    '      }',
    '    });',
    '    res.on("error", fallback);',
    '  });',
    '  req.on("error", fallback);',
    '  req.on("timeout", () => { req.destroy(); fallback(); });',
    '  req.end(input);',
    '});',
    "",
  ].join("\n");
}

function quotePosix(path: string): string {
  return `'${path.replace(/'/g, "'\\''")}'`;
}

export function systemRootOf(env: Record<string, string | undefined>): string | undefined {
  const name = Object.keys(env).find((key) => key.toLowerCase() === "systemroot");
  return name === undefined ? undefined : env[name];
}

function windowsShell(systemRoot: string | undefined): string {
  return systemRoot && /^[A-Za-z]:\\[\w.\\-]+$/.test(systemRoot) ? join(systemRoot, "System32", "cmd.exe") : "cmd.exe";
}

export function hookCommand(node: string, relay: string, platform: string, systemRoot?: string): string {
  if (platform === "win32") {
    return `${windowsShell(systemRoot)} /d /s /c "if exist "${relay}" ("${node}" "${relay}") else exit /b 0"`;
  }
  return `[ -f ${quotePosix(relay)} ] && [ -x ${quotePosix(node)} ] && exec ${quotePosix(node)} ${quotePosix(relay)} || true`;
}

export function hooksFile(command: string): Record<string, unknown> {
  return {
    [PLUGIN_DIR_NAME]: {
      enabled: true,
      PreToolUse: [{ matcher: WATCHED_TOOL, hooks: [{ type: "command", command, timeout: HOOK_TIMEOUT_SECONDS }] }],
    },
  };
}

export function pluginFile(version: string): Record<string, string> {
  return {
    name: PLUGIN_DIR_NAME,
    displayName: "Fuyu island approval",
    description: "Asks the Fuyu island before Antigravity runs a command. Installed by the Fuyu plugin; remove that plugin to remove this.",
    managedBy: "fuyu",
    version,
  };
}

export function antigravityPresent(layout: Layout): boolean {
  return existsSync(layout.gemini);
}

export function install(layout: Layout, options: { node: string; platform: string; systemRoot?: string; version: string; port: number; key: string }): void {
  mkdirSync(layout.dir, { recursive: true });
  writeFileSync(join(layout.dir, "plugin.json"), `${JSON.stringify(pluginFile(options.version), null, 2)}\n`, "utf8");
  writeFileSync(layout.relay, relaySource(), "utf8");
  writeFileSync(layout.target, JSON.stringify({ port: options.port, key: options.key }), { encoding: "utf8", mode: 0o600 });
  if (options.platform !== "win32") chmodSync(layout.target, 0o600);
  writeFileSync(join(layout.dir, "hooks.json"), `${JSON.stringify(hooksFile(hookCommand(options.node, layout.relay, options.platform, options.systemRoot)), null, 2)}\n`, "utf8");
}

export function installed(layout: Layout): boolean {
  try {
    const hooks = JSON.parse(readFileSync(join(layout.dir, "hooks.json"), "utf8")) as Record<string, unknown>;
    return Boolean(hooks[PLUGIN_DIR_NAME]);
  } catch {
    return false;
  }
}

export function uninstall(layout: Layout): void {
  rmSync(layout.dir, { recursive: true, force: true });
}
