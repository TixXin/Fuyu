import { windowSlots } from "../../../features/plugin-kernel/slots";
import "./pageBuiltins";
import { registerBuiltinRunners } from "./runnerBuiltins";
import { TIED_SLOT_ORDER } from "./runnerManifest";

let reserved = false;

export function reserveIslandSlots(): void {
  registerBuiltinRunners();
  if (reserved) return;
  reserved = true;
  const registry = windowSlots("island");
  for (const entry of TIED_SLOT_ORDER) {
    registry.reserve(entry.slot, entry.id, entry.owner);
  }
}

reserveIslandSlots();
