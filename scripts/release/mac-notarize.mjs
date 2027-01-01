export const NOTARY_ENV = ["APPLE_API_ISSUER", "APPLE_API_KEY", "APPLE_API_KEY_PATH"];
export const ISSUER_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function developerIdentity(findIdentityOutput) {
  return /"(Developer ID Application: [^"]+)"/.exec(findIdentityOutput ?? "")?.[1] ?? null;
}

export function notaryProblem(env) {
  const missing = NOTARY_ENV.filter((name) => !env[name]);
  if (missing.length > 0) return `${missing.join(", ")} not set, so Apple cannot notarize the Mac build; they are the App Store Connect API key's Issuer ID, Key ID and the path of its AuthKey .p8 file`;
  if (!ISSUER_PATTERN.test(env.APPLE_API_ISSUER)) return "APPLE_API_ISSUER is not an Issuer ID (a 36-character UUID with dashes, shown at the top of App Store Connect, Users and Access, Integrations, Keys); the Key ID does not go there";
  return null;
}

export function notaryArgs(env) {
  return ["--key", env.APPLE_API_KEY_PATH, "--key-id", env.APPLE_API_KEY, "--issuer", env.APPLE_API_ISSUER];
}

export function notarizedProblem(run, file, env) {
  const submitted = run("xcrun", ["notarytool", "submit", file, ...notaryArgs(env), "--wait", "--timeout", "45m", "--output-format", "json"], { capture: true, allowFailure: true });
  let verdict = {};
  try {
    verdict = JSON.parse(submitted.stdout || "{}");
  } catch {
  }
  if (verdict.status !== "Accepted") return `Apple did not accept ${file} (status: ${verdict.status ?? "unknown"}${verdict.id ? `, submission ${verdict.id}; see xcrun notarytool log ${verdict.id}` : ""})`;
  return null;
}

export function notarizeDmg(run, dmg, { identity, env }) {
  const signed = run("codesign", ["--force", "--sign", identity, "--timestamp", dmg], { capture: true, allowFailure: true });
  if (signed.status !== 0) return `codesign could not sign ${dmg}: ${`${signed.stderr ?? ""}`.trim()}`;
  const refused = notarizedProblem(run, dmg, env);
  if (refused) return refused;
  const stapled = run("xcrun", ["stapler", "staple", dmg], { capture: true, allowFailure: true });
  return stapled.status === 0 ? null : `stapler could not staple ${dmg}: ${`${stapled.stderr ?? ""}`.trim()}`;
}

export function appNotarizedProblem(run, app) {
  const first = run("xcrun", ["stapler", "validate", app], { capture: true, allowFailure: true });
  if (first.status === 0) return null;
  const stapled = run("xcrun", ["stapler", "staple", app], { capture: true, allowFailure: true });
  return stapled.status === 0 ? null : `${app} is not notarized (stapler: ${`${stapled.stderr ?? ""}`.trim()})`;
}
