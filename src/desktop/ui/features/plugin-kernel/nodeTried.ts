import type { HostNodeStatus, HostNodeTried } from "./types.ts";

export type NodeTriedText = {
  shared: (path: string) => string;
  relative: (path: string) => string;
  old: (path: string, version: string, minimum: string) => string;
  broken: (path: string, detail: string) => string;
  whatToDo: string;
};

function sentence(text: NodeTriedText, tried: HostNodeTried): string {
  switch (tried.reason) {
    case "old":
      return text.old(tried.path, tried.version, tried.minimum);
    case "broken":
      return text.broken(tried.path, tried.detail);
    default:
      return text[tried.reason](tried.path);
  }
}

export function nodeTriedLines(text: NodeTriedText, node: HostNodeStatus | null | undefined): string[] {
  const tried = node?.state === "failed" ? (node.tried ?? []) : [];
  return tried.length > 0 ? [...tried.map((entry) => sentence(text, entry)), text.whatToDo] : [];
}
