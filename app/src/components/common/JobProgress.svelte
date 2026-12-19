<script lang="ts">
  /**
   * Progress of the running job (spec 9.4 wizard step 6, header while busy): label, step n of m,
   * how long it has run, a bar, what the step is doing right now (the dataset being read), and
   * Stop when the core can still stop it (before it writes). A step can take a minute without
   * a new step number, so the bar carries a moving stripe while the job runs: it shows the app
   * is working, not how far it is. One polite live region stays in the footer; this one is not
   * live, so steps are not read out twice.
   */
  import Square from '@lucide/svelte/icons/square';
  import { Button } from '@/components/ui/button';
  import { Progress } from '@/components/ui/progress';
  import type { JobProgress } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';
  import { elapsedText, jobAria } from '@/lib/job';
  import { cn } from '@/lib/utils';

  let { job, compact = false, class: className = '' }: { job: JobProgress | null; compact?: boolean; class?: string } = $props();
  let stopping = $state(false);
  $effect(() => {
    if (!job) stopping = false;
  });
  async function stop() {
    stopping = true;
    await app.cancel();
  }

  // The clock starts when this job is first seen here (the id is the dependency, not the
  // object: every step is a new object).
  const id = $derived(job?.job ?? null);
  let elapsed = $state(0);
  $effect(() => {
    if (!id) return;
    const t0 = Date.now();
    elapsed = 0;
    const timer = setInterval(() => (elapsed = Date.now() - t0), 1000);
    return () => clearInterval(timer);
  });
</script>

{#if job}
  <div class={cn('flex min-w-0 items-center gap-2', compact ? 'w-60 lg:w-96' : 'w-full', className)} data-job={job.job}>
    <div class="grid min-w-0 flex-1 grid-cols-1 gap-1">
      <div class="flex items-baseline justify-between gap-2 text-[12px]">
        <span class="truncate" title={job.label}>{job.label}</span>
        <span class="text-muted-foreground mono shrink-0">{job.step} of {job.steps} · {elapsedText(elapsed)}</span>
      </div>
      <div class="job-bar relative overflow-hidden rounded-full">
        <Progress value={job.step} max={job.steps} class="h-1" aria-label={jobAria(job)} />
        <span class="job-stripe" aria-hidden="true"></span>
      </div>
      {#if job.detail}
        <span class="text-muted-foreground truncate text-[11px]" title={job.detail}>{job.detail}</span>
      {/if}
    </div>
    {#if job.cancellable}
      <Button variant="outline" size="xs" class="shrink-0" disabled={stopping} onclick={stop} aria-label={`Stop: ${job.label}`}><Square aria-hidden="true" /> {stopping ? 'Stopping…' : 'Stop'}</Button>
    {/if}
  </div>
{/if}

<style>
  .job-stripe {
    position: absolute;
    inset: 0;
    width: 30%;
    background: linear-gradient(90deg, transparent, color-mix(in oklab, var(--foreground) 35%, transparent), transparent);
    animation: job-stripe 1.6s linear infinite;
    pointer-events: none;
  }
  @keyframes job-stripe {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .job-stripe {
      display: none;
    }
  }
</style>
