import { router } from "expo-router";
import { Component, type ReactNode } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../i18n/useText.ts";
import { font, radius, space } from "../theme/tokens.ts";
import { useTheme } from "../theme/useTheme.ts";

function FallbackView({ onReset }: { onReset: () => void }) {
  const palette = useTheme();
  const t = useText();
  const goHome = () => {
    onReset();
    router.replace("/");
  };
  return (
    <View style={[styles.wrap, { backgroundColor: palette.background }]}>
      <Text accessibilityRole="header" style={[styles.title, { color: palette.text }]}>
        {t("errorBoundaryTitle")}
      </Text>
      <Text style={[styles.body, { color: palette.textMuted }]}>{t("errorBoundaryBody")}</Text>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t("errorBoundaryHome")}
        onPress={goHome}
        style={[styles.button, { backgroundColor: palette.ink }]}
      >
        <Text style={[styles.buttonText, { color: palette.onInk }]}>{t("errorBoundaryHome")}</Text>
      </Pressable>
    </View>
  );
}

type Props = { children: ReactNode };
type State = { hasError: boolean };

export class RootErrorBoundary extends Component<Props, State> {
  state: State = { hasError: false };

  static getDerivedStateFromError(): State {
    return { hasError: true };
  }

  componentDidCatch(): void {
    return;
  }

  render() {
    if (this.state.hasError) {
      return <FallbackView onReset={() => this.setState({ hasError: false })} />;
    }
    return this.props.children;
  }
}

const styles = StyleSheet.create({
  wrap: { flex: 1, alignItems: "center", justifyContent: "center", padding: space.xl, gap: space.md },
  title: { fontSize: font.title, fontWeight: "700", textAlign: "center" },
  body: { fontSize: font.body, lineHeight: 21, textAlign: "center", maxWidth: 320 },
  button: { marginTop: space.sm, minHeight: 46, paddingHorizontal: space.xl, borderRadius: radius.pill, alignItems: "center", justifyContent: "center" },
  buttonText: { fontSize: font.body, fontWeight: "600" },
});
