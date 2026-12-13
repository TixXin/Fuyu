import { ccConnectV1 } from "../../../lib/cc-connect/service";
import { windowServices } from "../../plugin-kernel/services";

export const PUSH_GROUP = "Fuyu";

const ccConnect = windowServices.get(ccConnectV1);

export function sendCcConnect(host: string, project: string, key: string, text: string) {
  return ccConnect.send({ host, project, key, text });
}
