import { LayoutAnimation, Platform } from "react-native";

const SPRING_CONFIG = {
  duration: 240,
  create: { type: LayoutAnimation.Types.easeInEaseOut, property: LayoutAnimation.Properties.opacity },
  update: { type: LayoutAnimation.Types.spring, springDamping: 0.85 },
  delete: { type: LayoutAnimation.Types.easeInEaseOut, property: LayoutAnimation.Properties.opacity },
};

export function animateLayout(reduced: boolean): void {
  if (reduced || Platform.OS === "web") return;
  try {
    LayoutAnimation.configureNext(SPRING_CONFIG);
  } catch {
    return;
  }
}
