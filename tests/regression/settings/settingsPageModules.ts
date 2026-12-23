const PAGE_MODULES = import.meta.glob([
  "../../../src/desktop/ui/features/*/plugin/settings.tsx",
  "../../../src/desktop/ui/features/*/*SettingsPage.tsx",
  "../../../src/desktop/ui/features/*/settings/*Page.tsx",
  "../../../src/desktop/ui/features/timer/*Group.tsx",
  "../../../src/desktop/ui/features/updater/contributors/ContributorsSection.tsx",
  "../../../src/desktop/ui/features/agent-status/AgentRemoteHostsSettings.tsx",
  "../../../src/desktop/ui/features/agent-status/approvals/AgentApprovalSettings.tsx",
  "../../../src/desktop/ui/features/agent-status/sounds/SoundSettingsSection.tsx",
  "../../../src/desktop/ui/windows/settings/*Page.tsx",
  "../../../src/desktop/ui/windows/settings/*/*Page.tsx",
  "../../../src/desktop/ui/windows/settings/sections/DisplaySettingsSection.tsx",
]);

export async function loadSettingsPages(): Promise<void> {
  for (const load of Object.values(PAGE_MODULES)) await load();
}
