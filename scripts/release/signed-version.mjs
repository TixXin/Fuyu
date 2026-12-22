import { existsSync, readFileSync } from "node:fs";

export function signedVersion(signature) {
  let text;
  try {
    text = Buffer.from(`${signature}`.trim(), "base64").toString("utf8");
  } catch {
    return null;
  }
  const comment = text.split(/\r?\n/).find((line) => line.startsWith("trusted comment: "));
  if (!comment) return null;
  const field = comment.slice("trusted comment: ".length).split("\t").find((part) => part.startsWith("version:"));
  return field ? field.slice("version:".length) : null;
}

export function signedVersionProblem(signature, version, name = "the signature") {
  const signed = signedVersion(signature);
  if (!signed) return `${name} carries no signed version; sign it with tauri signer sign --app-version ${version}`;
  if (signed.replace(/^v/, "") !== `${version}`.replace(/^v/, "")) return `${name} is signed for version ${signed}, not ${version}`;
  return null;
}

export function signatureFileProblem(path, version) {
  if (!existsSync(path)) return `${path} is missing`;
  return signedVersionProblem(readFileSync(path, "utf8"), version, path);
}
