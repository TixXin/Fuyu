const FAINTEST_FILL = "rgba(0, 0, 0, 0.004)";
const REPAINT_MS = 50;

export function repaintStage(shell: Element) {
  shell.closest(".stage")?.animate([{ backgroundColor: FAINTEST_FILL }, { backgroundColor: FAINTEST_FILL }], REPAINT_MS);
}
