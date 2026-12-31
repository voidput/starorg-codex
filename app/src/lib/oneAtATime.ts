/**
 * A read that never piles up: while one runs, any number of calls make one more, which starts
 * after it. Each call is done when a read that began after the call is done. Node tests
 * (tests/oneatatime.test.ts).
 */
export function oneAtATime(read: () => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null;
  let next: Promise<void> | null = null;
  const run = (): Promise<void> => {
    if (!running) {
      running = read().finally(() => (running = null));
      return running;
    }
    next ??= running
      .catch(() => {})
      .then(() => {
        next = null;
        return run();
      });
    return next;
  };
  return run;
}
