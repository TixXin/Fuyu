import { join } from "node:path";
import { notaryArgs, notaryProblem } from "../../../../../scripts/release/mac-notarize.mjs";
import { places } from "./identity.mjs";

export const FINISHING = {
  sign: { type: "string" },
  notarize: { type: "boolean", default: false },
  dmg: { type: "boolean", default: false },
};

const UNNAMED = "-";

export function finishProblem({ sign, notarize }, env = process.env) {
  if (sign !== undefined && !sign.trim()) return `--sign is empty: name a certificate, or give ${UNNAMED} to sign without one`;
  if (!notarize) return null;
  return sign && sign !== UNNAMED ? notaryProblem(env) : "--notarize needs --sign: Apple only notarizes what is signed with a Developer ID";
}

export function finishSteps({ identity, app, entitlements, work, image }, { sign, notarize, dmg }, env = process.env) {
  const at = places(identity);
  const steps = [];
  const step = (command, args, said = args) => steps.push({ command, args, said });
  const signed = (path, ...more) => step("codesign", ["--force", "--sign", sign, ...(sign === UNNAMED ? [] : ["--timestamp"]), ...more, path]);
  const notarized = (sent, stapled) => {
    const args = ["notarytool", "submit", sent, "--wait", "--timeout", "45m"];
    step("xcrun", [...args, ...notaryArgs(env)], args);
    step("xcrun", ["stapler", "staple", stapled]);
  };
  if (sign) {
    signed(join(app, at.adapter));
    signed(join(app, at.command), "--options", "runtime", "--identifier", `${identity.identifier}.cli`);
    signed(app, "--options", "runtime", "--entitlements", entitlements);
    step("codesign", ["--verify", "--deep", "--strict", app]);
  }
  if (notarize) {
    const archive = join(work, "notarize.zip");
    step("ditto", ["-c", "-k", "--keepParent", app, archive]);
    notarized(archive, app);
  }
  if (dmg) {
    const folder = join(work, "dmg");
    step("mkdir", ["-p", folder]);
    step("ditto", [app, join(folder, `${identity.productName}.app`)]);
    step("ln", ["-s", "/Applications", join(folder, "Applications")]);
    step("hdiutil", ["create", "-volname", identity.productName, "-srcfolder", folder, "-format", "UDZO", "-ov", image]);
    if (sign) signed(image);
    if (notarize) notarized(image, image);
  }
  return steps;
}
