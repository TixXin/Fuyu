import { useEffect, useSyncExternalStore } from "react";
import {
  layoutAvailabilitySnapshot,
  probeLayoutAvailability,
  subscribeLayoutAvailability,
} from "./layoutPreviewRegistry";

export function useLayoutAvailability(): string {
  useEffect(probeLayoutAvailability, []);
  return useSyncExternalStore(subscribeLayoutAvailability, layoutAvailabilitySnapshot);
}
