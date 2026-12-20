import { Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { providerName } from "../agents.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import type { NewSessionAgentOption, NewSessionDirOption, NewSessionPermissionMode } from "./newSessionState.ts";

export function NewSessionDirPicker({
  palette,
  dirs,
  selectedId,
  onSelect,
}: {
  palette: Palette;
  dirs: NewSessionDirOption[];
  selectedId: string | null;
  onSelect: (id: string) => void;
}) {
  const t = useText();
  return (
    <View style={styles.section}>
      <Text style={[styles.label, { color: palette.textMuted }]}>{t("newSessionFolder")}</Text>
      <Text style={[styles.hint, { color: palette.subtle }]}>{t("newSessionFolderHint")}</Text>
      <View style={styles.list}>
        {dirs.map((dir) => {
          const selected = dir.id === selectedId;
          return (
            <Pressable
              key={dir.id}
              accessibilityRole="radio"
              accessibilityState={{ selected }}
              accessibilityLabel={`${dir.label} ${dir.path}`}
              onPress={() => {
                hapticTap();
                onSelect(dir.id);
              }}
              style={[
                styles.dirRow,
                {
                  backgroundColor: palette.surface,
                  borderColor: selected ? palette.accent : palette.border,
                },
              ]}
            >
              <Icon name="folder" size={18} color={selected ? palette.accent : palette.textMuted} />
              <View style={styles.dirText}>
                <Text style={[styles.dirLabel, { color: palette.text }]}>{dir.label}</Text>
                <Text style={[styles.dirPath, { color: palette.textMuted }]}>{dir.path}</Text>
              </View>
              {selected ? <Icon name="check" size={18} color={palette.accent} /> : null}
            </Pressable>
          );
        })}
      </View>
    </View>
  );
}

export function NewSessionAgentAndPermissionPicker({
  palette,
  agents,
  activeAgent,
  permissionMode,
  onSelectAgent,
  onSelectMode,
}: {
  palette: Palette;
  agents: NewSessionAgentOption[];
  activeAgent: NewSessionAgentOption | null;
  permissionMode: NewSessionPermissionMode;
  onSelectAgent: (provider: string) => void;
  onSelectMode: (mode: NewSessionPermissionMode) => void;
}) {
  const t = useText();
  const modeLabel = (mode: NewSessionPermissionMode) =>
    mode === "plan" ? t("newSessionPermPlan") : mode === "acceptEdits" ? t("newSessionPermAcceptEdits") : t("newSessionPermDefault");
  const modeHint = (mode: NewSessionPermissionMode) =>
    mode === "plan" ? t("newSessionPermPlanHint") : mode === "acceptEdits" ? t("newSessionPermAcceptEditsWarn") : t("newSessionPermDefaultHint");

  return (
    <>
      <View style={styles.section}>
        <Text style={[styles.label, { color: palette.textMuted }]}>{t("newSessionAgent")}</Text>
        <View style={styles.chips}>
          {agents.map((agent) => {
            const selected = agent.provider === activeAgent?.provider;
            const label = providerName(agent.provider);
            return (
              <Pressable
                key={agent.provider}
                accessibilityRole="radio"
                accessibilityState={{ selected }}
                accessibilityLabel={label}
                onPress={() => {
                  hapticTap();
                  onSelectAgent(agent.provider);
                }}
                style={[
                  styles.chip,
                  {
                    backgroundColor: selected ? palette.accent : palette.surface,
                    borderColor: selected ? palette.accent : palette.border,
                  },
                ]}
              >
                <Text style={[styles.chipText, { color: selected ? palette.onAccent : palette.text }]}>{label}</Text>
              </Pressable>
            );
          })}
        </View>
      </View>

      {activeAgent ? (
        <View style={styles.section}>
          <Text style={[styles.label, { color: palette.textMuted }]}>{t("newSessionPermission")}</Text>
          <View style={styles.chips}>
            {activeAgent.permissionModes.map((mode) => {
              const selected = mode === permissionMode;
              const label = modeLabel(mode);
              return (
                <Pressable
                  key={mode}
                  accessibilityRole="radio"
                  accessibilityState={{ selected }}
                  accessibilityLabel={label}
                  onPress={() => {
                    hapticTap();
                    onSelectMode(mode);
                  }}
                  style={[
                    styles.chip,
                    {
                      backgroundColor: selected ? palette.accent : palette.surface,
                      borderColor: selected ? palette.accent : palette.border,
                    },
                  ]}
                >
                  <Text style={[styles.chipText, { color: selected ? palette.onAccent : palette.text }]}>{label}</Text>
                </Pressable>
              );
            })}
          </View>
          <Text style={[styles.hint, { color: permissionMode === "acceptEdits" ? palette.wait : palette.subtle }]}>
            {modeHint(permissionMode)}
          </Text>
        </View>
      ) : null}
    </>
  );
}

const styles = StyleSheet.create({
  section: { gap: 8 },
  label: { fontSize: 13, fontWeight: "700" },
  hint: { fontSize: 12.5, lineHeight: 18 },
  list: { gap: 8 },
  dirRow: { flexDirection: "row", alignItems: "center", gap: 10, minHeight: 52, paddingHorizontal: 14, paddingVertical: 10, borderRadius: 14, borderWidth: 1 },
  dirText: { flex: 1, minWidth: 0, gap: 2 },
  dirLabel: { fontSize: 15, fontWeight: "600" },
  dirPath: { fontSize: 12.5 },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  chip: { minHeight: 44, paddingHorizontal: 14, paddingVertical: 10, borderRadius: 12, borderWidth: 1, justifyContent: "center" },
  chipText: { fontSize: 14, fontWeight: "600" },
});
