import { externalPath } from "../src/core/externalLinks.ts";

export function redirectSystemPath({ path }: { path: string; initial: boolean }): string {
  try {
    return externalPath(path);
  } catch {
    return "/";
  }
}
