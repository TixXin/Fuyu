import { readFileSync } from "node:fs";
import { join } from "node:path";
import { INTERFACES } from "../../../packages/plugin-base/src/protocol.mjs";
import { APP_LATEST_VERSION } from "../../../packages/plugin-manifest/src/app/engines.mjs";
import { compareVersions, minVersion } from "../../../packages/plugin-manifest/src/index.mjs";

export function expectedCheckErrors(dir) {
  const floor = minVersion(JSON.parse(readFileSync(join(dir, "package.json"), "utf8")).engines.fuyu);
  const waits = compareVersions(floor, APP_LATEST_VERSION) > 0 && Object.values(INTERFACES).some((item) => item.since === floor);
  return waits ? ["engines"] : [];
}
