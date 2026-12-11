import { useState } from "react";
import { ActivityIndicator, Image, Pressable, StyleSheet, View, useWindowDimensions, type GestureResponderEvent, type LayoutChangeEvent } from "react-native";
import { nodeAt, nodeLabel, type DesktopNode, type DesktopShot } from "../../core/desktopView.ts";
import type { Palette } from "../../theme/tokens.ts";

type Props = {
  shot: DesktopShot | null;
  nodes: DesktopNode[];
  picked: DesktopNode | null;
  loading: boolean;
  palette: Palette;
  onPick: (node: DesktopNode) => void;
};

export function ShotView({ shot, nodes, picked, loading, palette, onPick }: Props) {
  const [room, setRoom] = useState(0);
  const screen = useWindowDimensions();
  const ratio = shot ? shot.height / shot.width : 1.25;
  const width = Math.min(room, (screen.height * MAX_SHARE) / ratio);
  const height = width * ratio;
  const layout = (event: LayoutChangeEvent) => setRoom(event.nativeEvent.layout.width);
  const press = (event: GestureResponderEvent) => {
    if (!width || !height) return;
    const node = nodeAt(nodes, event.nativeEvent.locationX / width, event.nativeEvent.locationY / height);
    if (node) onPick(node);
  };
  return (
    <View onLayout={layout} style={styles.room}>
      <View
        style={[
          styles.frame,
          {
            width: width || "100%",
            height: height || undefined,
            backgroundColor: palette.surface,
            borderColor: palette.border,
          },
        ]}
      >
        {shot ? <Image source={{ uri: shot.uri }} style={StyleSheet.absoluteFill} resizeMode="stretch" accessibilityIgnoresInvertColors /> : null}
        <Pressable accessibilityRole="imagebutton" onPress={press} style={StyleSheet.absoluteFill}>
          {nodes.map((node) =>
            node.box ? (
              <View
                key={node.ref}
                accessibilityLabel={nodeLabel(node)}
                pointerEvents="none"
                style={[
                  styles.box,
                  {
                    left: node.box.x * width,
                    top: node.box.y * height,
                    width: node.box.w * width,
                    height: node.box.h * height,
                    borderColor: node.enabled ? palette.run : palette.subtle,
                    borderWidth: picked?.ref === node.ref ? 3 : 1,
                    backgroundColor: picked?.ref === node.ref ? "rgba(47, 134, 214, 0.25)" : "transparent",
                  },
                ]}
              />
            ) : null,
          )}
        </Pressable>
        {loading ? (
          <View pointerEvents="none" style={styles.spinner}>
            <ActivityIndicator color={palette.textMuted} />
          </View>
        ) : null}
      </View>
    </View>
  );
}

const MAX_SHARE = 0.47;

const styles = StyleSheet.create({
  room: { width: "100%", alignItems: "center" },
  frame: {
    minHeight: 200,
    borderRadius: 16,
    borderWidth: StyleSheet.hairlineWidth,
    overflow: "hidden",
  },
  box: { position: "absolute", borderRadius: 4 },
  spinner: {
    position: "absolute",
    left: 0,
    right: 0,
    top: 0,
    bottom: 0,
    alignItems: "center",
    justifyContent: "center",
  },
});
