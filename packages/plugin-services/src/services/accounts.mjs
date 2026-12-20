import { hostService, hostValue } from "../hostFallback.mjs";

export const SIGN_IN_TIMEOUT_SECONDS = hostValue("SIGN_IN_TIMEOUT_SECONDS", 300);
export const REFRESH_BEFORE_SECONDS = hostValue("REFRESH_BEFORE_SECONDS", 120);
export const accountsV1 = hostService("accountsV1", "accounts/v1", "0.3.16-beta.1");
