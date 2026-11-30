<script lang="ts">
  /**
   * The running game data read, shown where a screen waits for it (under a "Read game data"
   * button): the same bar as the header, at full width, with the dataset being read.
   * Nothing while no such job runs.
   */
  import JobProgress from '@/components/common/JobProgress.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let { class: className = '' }: { class?: string } = $props();
  const job = $derived(app.job && (app.job.kind === 'extract' || app.job.kind === 'apply') ? app.job : null);
</script>

{#if job}
  <div class={cn('bg-card w-full max-w-md rounded-md border px-3 py-2 text-left', className)} role="status" aria-label="Reading game data">
    <JobProgress {job} />
  </div>
{/if}
