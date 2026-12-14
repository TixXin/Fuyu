import { useWindowDimensions } from "react-native";
import { computeLayoutMetrics, type LayoutMetrics } from "./layoutMetrics.ts";

export {
  COMPACT_SINGLE_COL_WIDTH,
  CONTENT_MAX_WIDTH,
  MODAL_MAX_WIDTH,
  NARROW_WIDTH,
  SESSION_MAX_WIDTH,
  SHEET_MAX_WIDTH,
  TABLET_WIDTH,
  computeLayoutMetrics,
  type LayoutMetrics,
} from "./layoutMetrics.ts";

export function useLayoutMetrics(): LayoutMetrics {
  const { width, height, fontScale } = useWindowDimensions();
  return computeLayoutMetrics(width, height, fontScale);
}
