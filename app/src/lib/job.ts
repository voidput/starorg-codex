// Wording for the running job's progress (components/common/JobProgress.svelte).

/** Time a job has run, as `m:ss` (`1:05`); hours as `h:mm:ss`. */
export function elapsedText(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

/** What a screen reader hears for the bar: label, step, and what the step is doing. */
export function jobAria(job: { label: string; step: number; steps: number; detail?: string | null }): string {
  return `${job.label}, step ${job.step} of ${job.steps}${job.detail ? `, ${job.detail}` : ''}`;
}
