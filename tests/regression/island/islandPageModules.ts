const PAGE_MODULES = import.meta.glob([
  "../../../src/desktop/ui/features/*/*Panel.tsx",
  "../../../src/desktop/ui/features/actions/plugin/ActionsPage.tsx",
  "../../../src/desktop/ui/features/agent-status/AgentEmptyState.tsx",
  "../../../src/desktop/ui/features/messages/Messages.tsx",
  "../../../src/desktop/ui/features/messages/arrivals/MessageArrivalsPanel.tsx",
  "../../../src/desktop/ui/features/todos/island/TodoIslandPage.tsx",
]);

export async function loadIslandPages(): Promise<void> {
  await Promise.all(Object.values(PAGE_MODULES).map((load) => load()));
}
