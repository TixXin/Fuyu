import {
  registerOnboardingAgentNotice,
  registerOnboardingRemoteHosts,
  registerOnboardingSetupStep,
} from "../../plugin-kernel/onboardingRegistry";
import { getAgentRemoteHosts, requestAgentTestNotice } from "../api";
import { AgentCardsAct } from "../onboarding/AgentCardsAct";
import { AgentConnectAct } from "../onboarding/AgentConnectAct";
import { previewSamples } from "../reminder-settings/previewSamples";
import { testNoticeRequest } from "../testNotice";

registerOnboardingSetupStep("agentCards", ({ settings, onSettingsChange }) => (
  <AgentCardsAct settings={settings} onSettingsChange={onSettingsChange} />
));

registerOnboardingSetupStep("agentConnect", ({ settings, onSettingsChange }) => (
  <AgentConnectAct settings={settings} onSettingsChange={onSettingsChange} />
));

registerOnboardingAgentNotice((event, seq, t) => {
  const samples = previewSamples(t.settings.agentNotice.preview.sample);
  const req = testNoticeRequest(event, samples, seq);
  return requestAgentTestNotice(req);
});

registerOnboardingRemoteHosts(() => getAgentRemoteHosts());
