import { defineSlot } from "../../plugin-kernel/slots";
import { useActionsMirror } from "../useActionsMirror";
import { OWNER } from "./owner.ts";

const runnerSlot = defineSlot<object>("island.runner/v1");

function ActionsMirrorRunner() {
  useActionsMirror();
  return null;
}

runnerSlot.add({ id: "actions.mirror", component: ActionsMirrorRunner }, OWNER);
