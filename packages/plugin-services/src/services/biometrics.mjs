import { hostService, hostValue } from "../hostFallback.mjs";

export const BIOMETRICS_TIMEOUT_SECONDS = hostValue("BIOMETRICS_TIMEOUT_SECONDS", 60);
export const biometricsV1 = hostService("biometricsV1", "biometrics/v1", "0.3.18-beta.4");
