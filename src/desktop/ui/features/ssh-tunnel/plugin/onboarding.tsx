import { registerOnboardingPushInstallExtra } from "../../plugin-kernel/onboardingRegistry";
import { PushTunnels } from "../onboarding/PushTunnels";

registerOnboardingPushInstallExtra("ssh-tunnel", PushTunnels);
