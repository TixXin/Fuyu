import { hostService } from "../hostFallback.mjs";

export const secretsV1 = hostService("secretsV1", "secrets/v1", "0.3.12-beta.2");
