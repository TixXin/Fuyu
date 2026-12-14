import { Pressable, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { sizeText, transferErrorKey } from "../../core/fileTransfer.ts";
import type { Job } from "../../core/transferQueue.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { isLargeFontScale } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";

type Props = { job: Job; palette: Palette; onCancel: () => void; onShare: () => void; onPreview: () => void; onSave?: () => void };

function Action({ label, a11yLabel, palette, onPress }: { label: string; a11yLabel: string; palette: Palette; onPress: () => void }) {
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={a11yLabel} onPress={onPress} style={({ pressed }) => [styles.action, { backgroundColor: pressed ? palette.fill : palette.group }]}>
      <Text numberOfLines={1} style={[styles.actionText, { color: palette.text }]}>
        {label}
      </Text>
    </Pressable>
  );
}

export function TransferRow({ job, palette, onCancel, onShare, onPreview, onSave }: Props) {
  const t = useText();
  const lang = useLang();
  const large = isLargeFontScale(useWindowDimensions().fontScale);
  const percent = job.total ? Math.floor((job.done / job.total) * 100) : 0;
  const live = job.state === "queued" || job.state === "running";
  const status =
    job.state === "queued"
      ? t("filesQueued")
      : job.state === "running"
        ? t(job.kind === "send" ? "filesSending" : "filesFetching", { percent })
        : job.state === "done"
          ? t(job.kind === "send" ? "filesSent" : "filesFetched")
          : job.state === "cancelled"
            ? t("filesCancelled")
            : t(transferErrorKey(job.error ?? "FAILED"));
  const tone = job.state === "failed" ? palette.danger : job.state === "done" ? palette.success : palette.textMuted;
  return (
    <View style={[styles.row, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.head}>
        <Icon name={job.kind === "send" ? "send" : "folder"} size={16} color={palette.textMuted} />
        <Text numberOfLines={large ? 3 : 1} style={[styles.name, { color: palette.text }]}>
          {job.name}
        </Text>
        <Text style={[styles.size, { color: palette.subtle }]}>{sizeText(job.total, lang)}</Text>
        {live ? (
          <Pressable accessibilityRole="button" accessibilityLabel={`${t("filesCancel")} ${job.name}`} onPress={onCancel} style={styles.cancelBtn}>
            <Icon name="close" size={18} color={palette.textMuted} />
          </Pressable>
        ) : null}
      </View>
      {live ? (
        <View style={[styles.track, { backgroundColor: palette.group }]}>
          <View style={[styles.bar, { width: `${percent}%`, backgroundColor: palette.ink }]} />
        </View>
      ) : null}
      <Text numberOfLines={2} style={[styles.status, { color: tone }]}>
        {status}
      </Text>
      {job.kind === "fetch" && job.state === "done" && job.result ? (
        <View style={styles.actions}>
          <Action label={t("filesShare")} a11yLabel={`${t("filesShare")} ${job.name}`} palette={palette} onPress={onShare} />
          <Action label={t("filesPreview")} a11yLabel={`${t("filesPreview")} ${job.name}`} palette={palette} onPress={onPreview} />
          {onSave ? <Action label={t("filesSaveTo")} a11yLabel={`${t("filesSaveTo")} ${job.name}`} palette={palette} onPress={onSave} /> : null}
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  row: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 12, gap: 8 },
  head: { flexDirection: "row", alignItems: "center", gap: 8 },
  name: { flex: 1, fontSize: 15, fontWeight: "600" },
  size: { fontSize: 12 },
  track: { height: 4, borderRadius: 2, overflow: "hidden" },
  bar: { height: 4, borderRadius: 2 },
  status: { fontSize: 13 },
  actions: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  action: { minHeight: 44, paddingHorizontal: 14, paddingVertical: 10, borderRadius: 22, alignItems: "center", justifyContent: "center", maxWidth: "100%" },
  actionText: { fontSize: 13, fontWeight: "600" },
  cancelBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center", marginRight: -8 },
});
