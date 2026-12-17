import { spawnSync } from "node:child_process";

export function createRunner(spawn = spawnSync) {
  const steps = [];
  const run = (label, command, args, options) => {
    const status = spawn(command, args, options).status ?? 1;
    steps.push({ label, status });
    return status;
  };
  const fail = (label, reason) => steps.push({ label, status: 1, reason });
  return { run, fail, steps };
}

export const failedSteps = (steps) => steps.filter((step) => step.status !== 0);

export const exitCodeOf = (steps) => failedSteps(steps)[0]?.status ?? 0;

export function summaryLines(steps) {
  if (!steps.length) return [];
  const failed = failedSteps(steps);
  return [
    `[test:changed] 汇总：${steps.length} 项，${steps.length - failed.length} 项通过，${failed.length} 项没过`,
    ...steps.map((step) => (step.status === 0 ? `  ✓ ${step.label}` : `  ✗ ${step.label}（${step.reason ?? `退出码 ${step.status}`}）`)),
  ];
}
