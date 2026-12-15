import { registerOnboardingSetupStep } from "../../plugin-kernel/onboardingRegistry";
import { PushAct } from "../onboarding/PushAct";

registerOnboardingSetupStep("push", ({ pushStep, onSkipPush }) => (
  <PushAct step={pushStep} onSkip={onSkipPush} />
));
