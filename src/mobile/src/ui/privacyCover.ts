export function shouldCoverApp(platform: string, state: string, prompting: boolean): boolean {
  return platform === "ios" && (state === "inactive" || state === "background") && !prompting;
}
