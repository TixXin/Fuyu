import { StyleSheet, Text, View, type StyleProp, type TextStyle } from "react-native";
import type { ApprovalView } from "./useApprovalView.ts";

export function ApprovalMeasure({ view, style }: { view: ApprovalView; style: StyleProp<TextStyle> }) {
  return (
    <View pointerEvents="none" accessibilityElementsHidden importantForAccessibility="no-hide-descendants" style={styles.box}>
      <Text onLayout={view.onLayout} onTextLayout={view.onTextLayout} style={style}>
        {view.text || " "}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  box: { position: "absolute", left: 0, right: 0, top: 0, height: 0, overflow: "hidden", opacity: 0 },
});
