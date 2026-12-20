import { useFocusEffect } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { Alert } from "react-native";
import { localCache } from "../../core/localCache.ts";
import { formatCacheBytes } from "../../core/localCacheFormat.ts";
import { useText } from "../../i18n/useText.ts";
import { hapticSuccess } from "../haptics.ts";
import { SettingsDivider, SettingsRow } from "./SettingsRow.tsx";

export function ClearCacheRow({ demo }: { demo: boolean }) {
  const t = useText();
  const [bytes, setBytes] = useState<number | null>(null);
  const [clearing, setClearing] = useState(false);
  const [cleared, setCleared] = useState(false);

  const refresh = useCallback(async () => {
    if (demo || !localCache.supported) {
      setBytes(null);
      return;
    }
    const summary = await localCache.stats().catch(() => ({ bytes: 0, desktops: 0, transcripts: 0 }));
    setBytes(summary.bytes);
    if (summary.bytes > 0) setCleared(false);
  }, [demo]);

  useFocusEffect(
    useCallback(() => {
      void refresh();
    }, [refresh]),
  );

  useEffect(() => {
    void refresh();
    const offAll = localCache.onCleared(() => setBytes(0));
    const offDesktop = localCache.onDesktopCleared(() => void refresh());
    return () => {
      offAll();
      offDesktop();
    };
  }, [refresh]);

  if (!localCache.supported) return null;

  const confirm = () => {
    if (demo) {
      Alert.alert(t("demoModeTitle"), t("demoNotAvailable"));
      return;
    }
    if (clearing) return;
    Alert.alert(t("cacheClearConfirmTitle"), t("cacheClearConfirmBody"), [
      { text: t("cancel"), style: "cancel" },
      {
        text: t("cacheClearConfirmAction"),
        style: "destructive",
        onPress: () => {
          setClearing(true);
          void localCache
            .clearAll()
            .then(() => {
              setBytes(0);
              setCleared(true);
              hapticSuccess();
            })
            .finally(() => setClearing(false));
        },
      },
    ]);
  };

  const value = demo ? null : bytes === null ? null : bytes > 0 ? formatCacheBytes(bytes) : t("cacheEmptySize");
  const subtitle = demo ? t("demoNotAvailable") : clearing ? t("cacheClearing") : cleared ? t("cacheClearedHint") : t("cacheClearHint");

  return (
    <>
      <SettingsDivider />
      <SettingsRow
        icon="trash"
        title={t("cacheClearTitle")}
        subtitle={subtitle}
        value={value}
        busy={clearing}
        disabled={clearing}
        chevron={false}
        onPress={confirm}
      />
    </>
  );
}
