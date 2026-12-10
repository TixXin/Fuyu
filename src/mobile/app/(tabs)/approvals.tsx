import { useText } from "../../src/i18n/useText.ts";
import { EmptyState } from "../../src/ui/EmptyState.tsx";

export default function ApprovalsScreen() {
  const t = useText();
  return <EmptyState message={t("approvalsEmpty")} />;
}
