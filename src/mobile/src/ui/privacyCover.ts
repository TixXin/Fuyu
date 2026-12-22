export function shouldCoverApp(state: string, prompting: boolean): boolean {
  return (state === "inactive" || state === "background") && !prompting;
}
