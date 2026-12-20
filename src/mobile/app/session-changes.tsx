import { Redirect, useLocalSearchParams } from "expo-router";
import { SESSION_EDITS_ROUTE } from "../src/ui/session/editsRoutes.ts";

export default function LegacySessionChanges() {
  const params = useLocalSearchParams<Record<string, string>>();
  return <Redirect href={{ pathname: SESSION_EDITS_ROUTE, params }} />;
}
