export const DEFAULT_PAGE_TOTAL_TIMEOUT_MS = 180_000;

export function readPageTotalTimeoutMs(env = process.env) {
  const parsed = Number(env.REGRESSION_PAGE_TIMEOUT_MS);
  return Number.isInteger(parsed) && parsed > 0 ? parsed : DEFAULT_PAGE_TOTAL_TIMEOUT_MS;
}

export class PageTimeoutError extends Error {
  constructor(page, timeoutMs) {
    super(`✗ ${page}  timed out after ${(timeoutMs / 1000).toFixed(1)}s (total page limit)`);
    this.name = "PageTimeoutError";
    this.page = page;
    this.timeoutMs = timeoutMs;
  }
}

export async function withPageTotalTimeout(page, task, timeoutMs = readPageTotalTimeoutMs()) {
  if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) return task();
  let timer = null;
  try {
    return await Promise.race([
      Promise.resolve().then(task),
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new PageTimeoutError(page, timeoutMs)), timeoutMs);
        timer.unref?.();
      }),
    ]);
  } finally {
    if (timer) clearTimeout(timer);
  }
}

export async function runPagesWithTimeout({ queue, withSession, runOne, timeoutMs = readPageTotalTimeoutMs(), onResult = () => {} }) {
  let failed = 0;
  while (queue.length > 0) {
    let restartSession = false;
    await withSession(async (session) => {
      while (queue.length > 0) {
        const page = queue.shift();
        try {
          const result = await withPageTotalTimeout(page, () => runOne(session, page), timeoutMs);
          if (!result.passed) failed += 1;
          onResult(result);
        } catch (error) {
          if (error instanceof PageTimeoutError) {
            failed += 1;
            onResult({ passed: false, lines: [error.message] });
            restartSession = true;
            break;
          }
          throw error;
        }
      }
    });
    if (!restartSession) break;
  }
  return failed;
}
