import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { isAbsolute } from "node:path";
import { signingConfigPath } from "../build/signing-dir.mjs";

function decryptWindowsPassword(passwordFile) {
  if (process.platform !== "win32") {
    throw new Error("Local signing credentials use Windows DPAPI. Supply the three TAURI signing variables on other systems.");
  }
  const command = `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$secret = (Get-Content -LiteralPath $env:FUYU_RELEASE_PASSWORD_FILE -Raw).Trim() | ConvertTo-SecureString
$pointer = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret)
try {
  @{ password = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($pointer) } | ConvertTo-Json -Compress
} finally {
  [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($pointer)
}`;
  const childEnv = { ...process.env, FUYU_RELEASE_PASSWORD_FILE: passwordFile };
  delete childEnv.PSModulePath;
  const result = spawnSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", command], {
    encoding: "utf8",
    windowsHide: true,
    env: childEnv,
  });
  if (result.error || result.status !== 0) {
    throw new Error("Cannot unlock the local signing password. Run as the Windows user who configured it, or supply TAURI signing variables.");
  }
  const { password } = JSON.parse(result.stdout.replace(/^\uFEFF/, ""));
  if (typeof password !== "string") throw new Error("Invalid local signing password response.");
  return password;
}

function readKeychainPassword(service) {
  if (process.platform !== "darwin") {
    throw new Error("keychainService only works on macOS. Use passwordFile on Windows or supply the TAURI signing variables.");
  }
  const result = spawnSync("security", ["find-generic-password", "-s", service, "-w"], { encoding: "utf8" });
  if (result.error || result.status !== 0) {
    throw new Error(`Cannot read the signing password from the keychain item "${service}".`);
  }
  return result.stdout.replace(/\r?\n$/, "");
}

export function loadSigningEnvironment(env = process.env, options = {}) {
  if (env.TAURI_UPDATER_PUBKEY?.trim() || env.TAURI_SIGNING_PRIVATE_KEY?.trim()) return { ...env };

  const configPath = options.configPath ?? signingConfigPath(env);
  if (!existsSync(configPath)) return { ...env };
  const config = JSON.parse(readFileSync(configPath, "utf8").replace(/^\uFEFF/, ""));
  if (config.schemaVersion !== 1) throw new Error("Unsupported local signing configuration version.");
  const keychainService = typeof config.keychainService === "string" && config.keychainService.trim() ? config.keychainService.trim() : null;
  const fields = keychainService ? ["privateKeyPath", "publicKeyPath"] : ["privateKeyPath", "publicKeyPath", "passwordFile"];
  for (const field of fields) {
    if (typeof config[field] !== "string" || !isAbsolute(config[field]) || !existsSync(config[field])) {
      throw new Error(`Missing or invalid ${field} in the local signing configuration.`);
    }
  }
  const pubkey = readFileSync(config.publicKeyPath, "utf8").trim();
  if (!pubkey) throw new Error("The local updater public key is empty.");
  const unlock = () => keychainService
    ? (options.readKeychain ?? readKeychainPassword)(keychainService)
    : (options.decryptPassword ?? decryptWindowsPassword)(config.passwordFile);
  return {
    ...env,
    TAURI_UPDATER_PUBKEY: pubkey,
    TAURI_SIGNING_PRIVATE_KEY: config.privateKeyPath,
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? unlock(),
  };
}
