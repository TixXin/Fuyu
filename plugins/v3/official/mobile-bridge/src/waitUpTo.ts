export function waitUpTo(work: Promise<unknown>, ms: number): Promise<void> {
  return new Promise((resolve) => {
    // eslint-disable-next-line fuyu/no-unmanaged-timer -- runs while the plugin is being unloaded, when ctx timers may already be cancelled
    const timer = setTimeout(resolve, ms);
    const done = () => {
      clearTimeout(timer);
      resolve();
    };
    work.then(done, done);
  });
}
