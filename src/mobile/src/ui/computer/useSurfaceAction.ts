import { Alert } from "react-native";
import { errorCode } from "../../core/connection.ts";
import { canCall, surfaceErrorKey, type SurfaceInfo } from "../../core/surfaces.ts";
import { useText } from "../../i18n/useText.ts";

export function useSurfaceAction(info: SurfaceInfo | undefined, title: string) {
  const t = useText();
  return async (method: string, run: () => Promise<unknown>) => {
    if (!canCall(info, method)) {
      Alert.alert(t("pcTurnOnTitle", { name: title }), t("pcLevelOffBody"));
      return null;
    }
    try {
      return await run();
    } catch (failure) {
      Alert.alert(t("clipFailedTitle"), t(surfaceErrorKey(errorCode(failure))));
      return null;
    }
  };
}
