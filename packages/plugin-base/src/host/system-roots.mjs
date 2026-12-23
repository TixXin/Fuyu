import { execFileSync } from "node:child_process";
import { X509Certificate } from "node:crypto";
import { join } from "node:path";
import tls from "node:tls";

export const PRINT_SYSTEM_ROOTS = "print-system-roots";
const DISTRUSTED_STORES = [
  "HKLM\\SOFTWARE\\Microsoft\\SystemCertificates",
  "HKCU\\SOFTWARE\\Microsoft\\SystemCertificates",
  "HKLM\\SOFTWARE\\Microsoft\\EnterpriseCertificates",
  "HKLM\\SOFTWARE\\Policies\\Microsoft\\SystemCertificates",
  "HKCU\\SOFTWARE\\Policies\\Microsoft\\SystemCertificates",
];

export function thumbprintsIn(listing) {
  return new Set([...listing.matchAll(/\\Certificates\\([0-9a-f]{40})\s*$/gim)].map((match) => match[1].toUpperCase()));
}

export function withoutDistrusted(certificates, thumbprints) {
  if (thumbprints.size === 0) return certificates;
  return certificates.filter((pem) => !thumbprints.has(new X509Certificate(pem).fingerprint.replaceAll(":", "")));
}

function distrustedOnWindows() {
  const reg = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "reg.exe");
  const listings = DISTRUSTED_STORES.map((store) => {
    try {
      return execFileSync(reg, ["query", `${store}\\Disallowed\\Certificates`], { encoding: "latin1", stdio: ["ignore", "pipe", "ignore"], windowsHide: true });
    } catch {
      return "";
    }
  });
  return thumbprintsIn(listings.join("\n"));
}

if (process.argv[2] === PRINT_SYSTEM_ROOTS) {
  const certificates = tls.getCACertificates("system");
  process.stdout.write(JSON.stringify(process.platform === "win32" ? withoutDistrusted(certificates, distrustedOnWindows()) : certificates));
}
