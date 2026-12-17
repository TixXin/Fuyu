import { Redirect, useLocalSearchParams } from "expo-router";
import { SESSION_EDIT_FILE_ROUTE } from "../src/ui/session/editsRoutes.ts";

export default function LegacySessionDiff() {
  const params = useLocalSearchParams<Record<string, string>>();
  return <Redirect href={{ pathname: SESSION_EDIT_FILE_ROUTE, params }} />;
}
