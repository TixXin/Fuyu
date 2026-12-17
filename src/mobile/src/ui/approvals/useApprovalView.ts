import { useMemo, useState } from "react";
import { useWindowDimensions, type LayoutChangeEvent, type TextLayoutEvent } from "react-native";
import type { Approval } from "./ApprovalCard.tsx";
import { approvalDetail, detailText, type ApprovalDetail } from "./approvalDetail.ts";
import { approvalGate, estimateLines, fits, hiddenLines, type Gate } from "./approvalGate.ts";

export type ApprovalView = {
  identity: string;
  tapKey: string;
  detail: ApprovalDetail;
  text: string;
  fit: boolean;
  measuring: boolean;
  expanded: boolean;
  gate: Gate;
  hidden: number;
  expand: () => void;
  collapse: () => void;
  onLayout: (event: LayoutChangeEvent) => void;
  onTextLayout: (event: TextLayoutEvent) => void;
};

export function approvalIdentity(item: Pick<Approval, "agent" | "sessionId" | "id" | "receivedAt">): string {
  return [item.agent, item.sessionId, item.id, item.receivedAt].join("\u0000");
}

export function useApprovalView(item: Approval, limit: number, fontSize: number, inset: number, inline = false): ApprovalView {
  const identity = approvalIdentity(item);
  const { fontScale } = useWindowDimensions();
  const detail = useMemo(() => approvalDetail(item), [item]);
  const text = useMemo(() => detailText(detail), [detail]);
  const [open, setOpen] = useState<string | null>(null);
  const [width, setWidth] = useState(0);
  const [measured, setMeasured] = useState<{ text: string; lines: number } | null>(null);
  const lines = measured && measured.text === text ? measured.lines : null;
  const estimated = estimateLines(text, width, fontSize, fontScale);
  const fit = fits(limit, lines, estimated);
  const expanded = open === identity;
  return {
    identity,
    tapKey: `${identity}\u0000${expanded ? "open" : "shut"}\u0000${text}`,
    detail,
    text,
    fit,
    measuring: lines === null,
    expanded,
    gate: approvalGate(detail, { expanded, fit, inline }),
    hidden: hiddenLines(limit, lines, estimated, text),
    expand: () => setOpen(identity),
    collapse: () => setOpen(null),
    onLayout: (event) => {
      const next = Math.max(0, Math.floor(event.nativeEvent.layout.width - inset * 2));
      setWidth((current) => (current === next ? current : next));
    },
    onTextLayout: (event) => {
      const count = event.nativeEvent.lines.length;
      setMeasured((current) => (current && current.text === text && current.lines === count ? current : { text, lines: count }));
    },
  };
}
