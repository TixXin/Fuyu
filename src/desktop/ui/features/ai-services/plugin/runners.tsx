import { useTranslationSettings } from "../../../lib/ai-services/useTranslationSettings";
import { defineSlot } from "../../plugin-kernel/slots";
import { useAiServiceSync } from "../useAiServiceSync";
import { OWNER } from "./owner.ts";

const runnerSlot = defineSlot("island.runner/v1");

function AiServicesSyncRunner() {
  const [settings] = useTranslationSettings();
  useAiServiceSync(settings.customBaseUrl);
  return null;
}

runnerSlot.add({ id: "ai-services.sync", component: AiServicesSyncRunner }, OWNER);
