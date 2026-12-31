<script lang="ts">
  /**
   * Apply on the chosen channels with progress per sub-step and Stop while the core can still stop
   * (reading game data is the long, memory-heavy part), then Done with CLI automation (spec 9.4).
   * A returned report that is not "applied" (skipped: game running, ...) is shown as such.
   * Warnings are sentences (lib/messages `warningText`); paths sit behind "Technical details".
   * Before the channels: one line for every other change setup made (setupApply.ts), done, not
   * changed or failed, with what is left to do and a button to the place for it.
   */
  import Check from '@lucide/svelte/icons/check';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Circle from '@lucide/svelte/icons/circle';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import * as Alert from '@/components/ui/alert';
  import { Progress } from '@/components/ui/progress';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import type { ApplyReport, HooksStatus, JobProgress } from '@/lib/contract/types';
  import Archive from '@lucide/svelte/icons/archive';
  import History from '@lucide/svelte/icons/history';
  import { api } from '@/lib/contract/client';
  import { foreignAfter, isForeignWarning, toolFromWarning } from '@/lib/foreign';
  import type { ContractError } from '@/lib/contract/client';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import Square from '@lucide/svelte/icons/square';
  import { Button } from '@/components/ui/button';
  import PathText from '@/components/common/PathText.svelte';
  import { describeOutcome } from '@/lib/outcome';
  import { warningText } from '@/lib/messages';
  import { app } from '@/lib/stores/app.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { Place, ResultLine } from './setupApply';

  let {
    channels,
    phase,
    jobs,
    reports,
    lines,
    strings,
    error,
    onretry,
    onbackups,
    onplace,
  }: {
    channels: string[];
    phase: 'idle' | 'running' | 'done' | 'failed';
    jobs: Record<string, JobProgress>;
    reports: ApplyReport[];
    /** Every change but the game text, as it is made. */
    lines: ResultLine[];
    /** Game text is part of this setup. */
    strings: boolean;
    error: ContractError | null;
    onretry: () => void;
    /** Close setup and open Backups of this channel; `restore` opens the restore confirm. */
    onbackups: (channel: string, restore?: boolean) => void;
    /** Close setup and open the page where a line is finished or put right. */
    onplace: (p: Place) => void;
  } = $props();

  // Launch hooks only exist with the LUG Helper on Linux; elsewhere the card says what does.
  // Asked once when the step opens, so the card never shows one text and then flips.
  let hooks = $state<HooksStatus | null>(null);
  let hooksKnown = $state(false);
  $effect(() => {
    let live = true;
    api
      .hooksStatus()
      .then((h) => live && (hooks = h))
      .catch(() => live && (hooks = null))
      .finally(() => live && (hooksKnown = true));
    return () => (live = false);
  });
  const lug = $derived(!!hooks?.supported && hooks.scripts.some((s) => s.path !== null));
  const foreignOfReport = (rep: ApplyReport) =>
    rep.warnings.filter(isForeignWarning).map((w) => foreignAfter({ channel: rep.channel, tool: toolFromWarning(w) }));
  const otherWarnings = (rep: ApplyReport) => rep.warnings.filter((w) => !isForeignWarning(w));

  const TONE = { done: { tone: 'success', label: 'Done' }, kept: { tone: 'warning', label: 'Not changed' }, failed: { tone: 'destructive', label: 'Failed' } } as const;
  const STEPS = ['Checking the game is not running', 'Reading game data', 'Building text', 'Validating', 'Backing up and writing'];
  const reportOf = (ch: string) => reports.find((r) => r.channel === ch);
  const snippet = `starorg-codex apply --all --if-stale --timeout 60 --notify`;
</script>

{#if phase === 'done'}
  <div class="flex items-center gap-2 text-[15px] font-semibold"><CircleCheck class="text-success size-5" aria-hidden="true" /> StarOrg Codex is set up</div>
{:else if phase === 'failed'}
  <div class="flex items-center gap-2 text-[15px] font-semibold"><TriangleAlert class="text-warning size-5" aria-hidden="true" /> Not everything was set up</div>
{/if}

{#if lines.length}
  <ul class="bg-card/80 divide-y rounded-lg border" aria-label="What setup did" aria-live="polite" data-testid="finish-setup">
    {#each lines as l (l.id)}
      <li class="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-3 py-2">
        <span class="sm:w-28"><ToneBadge tone={TONE[l.state].tone} label={TONE[l.state].label} /></span>
        <span class="min-w-0 flex-1 basis-56">
          <span class="font-medium">{l.name}</span>
          <span class={l.state === 'failed' ? 'text-destructive' : 'text-muted-foreground'}>{l.text}</span>
          {#if l.next}<span class="block text-[12.5px]">{l.next}</span>{/if}
        </span>
        {#if l.go && phase !== 'running'}{@const go = l.go}<Button variant="outline" size="xs" class="pointer-coarse:min-h-11" onclick={() => onplace(go.place)}>{go.label}</Button>{/if}
      </li>
    {/each}
  </ul>
{/if}

{#if strings}
<ul class="grid gap-3" aria-label="Channels">
  {#each channels as ch (ch)}
    {@const job = jobs[ch]}
    {@const rep = reportOf(ch)}
    {@const at = rep ? STEPS.length + 1 : (job?.step ?? 0)}
    <li class="bg-card/80 rounded-lg border">
      <div class="flex items-center justify-between border-b px-3 py-2">
        <span class="font-semibold">{ch}</span>
        {#if rep && rep.result === 'applied'}
          <span class="text-success flex items-center gap-1.5"><Check class="size-4" aria-hidden="true" /> {int(rep.counts.changed)} strings changed</span>
        {:else if rep}
          <span class="text-warning flex items-center gap-1.5"><TriangleAlert class="size-4" aria-hidden="true" /> {describeOutcome(rep, 'apply', warningText).title}</span>
        {:else if job}
          <span class="text-muted-foreground flex items-center gap-2">
            {job.label}
            {#if job.cancellable && job.phase === 'running'}
              <Button variant="outline" size="xs" onclick={() => app.cancel()} aria-label={`Stop applying to ${ch}`}><Square aria-hidden="true" /> Stop</Button>
            {/if}
          </span>
        {:else}
          <span class="text-muted-foreground">Waiting</span>
        {/if}
      </div>
      <div class="grid gap-2 px-3 py-2">
        <Progress value={Math.min(at, STEPS.length)} max={STEPS.length} class="h-1" aria-label="{ch} progress" />
        <ol class="grid gap-1 sm:grid-cols-5">
          {#each STEPS as s, i (s)}
            {@const done = at > i + 1 || !!rep}
            {@const now = !rep && at === i + 1}
            <li class={cn('flex items-center gap-1.5 text-[12px]', done ? 'text-foreground' : now ? 'text-primary font-medium' : 'text-muted-foreground')}>
              {#if done}<Check class="text-success size-3.5 shrink-0" aria-hidden="true" />{:else if now}<LoaderCircle class="size-3.5 shrink-0 animate-spin" aria-hidden="true" />{:else}<Circle class="size-3.5 shrink-0" aria-hidden="true" />{/if}
              <span>{s}</span>
              <span class="sr-only">{done ? 'done' : now ? 'in progress' : 'waiting'}</span>
            </li>
          {/each}
        </ol>
        {#if rep && rep.result !== 'applied'}
          <Alert.Root variant="warning">
            <TriangleAlert aria-hidden="true" />
            <Alert.Title>{describeOutcome(rep, 'apply', warningText).title}</Alert.Title>
            <Alert.Description>{describeOutcome(rep, 'apply', warningText).detail}</Alert.Description>
          </Alert.Root>
        {:else if rep}
          {#if rep.recovered}<p class="text-muted-foreground text-[12px]">{rep.recovered}</p>{/if}
          {#each foreignOfReport(rep) as f (f.title)}
            <Alert.Root variant="warning" data-testid="foreign-after">
              <TriangleAlert aria-hidden="true" />
              <Alert.Title>{f.title}</Alert.Title>
              <Alert.Description>
                <p>{f.body}</p>
                {#if phase === 'done'}
                  <div class="mt-2 flex flex-wrap gap-2">
                    <Button variant="outline" size="xs" onclick={() => onbackups(rep.channel)}><Archive aria-hidden="true" /> Open backups</Button>
                    <Button variant="outline" size="xs" onclick={() => onbackups(rep.channel, true)}><History aria-hidden="true" /> Restore the original…</Button>
                  </div>
                {/if}
              </Alert.Description>
            </Alert.Root>
          {/each}
          {@const rest = otherWarnings(rep)}
          {#if rest.length}
            <Alert.Root variant="warning">
              <TriangleAlert aria-hidden="true" />
              <Alert.Title>{rest.length} warning{rest.length === 1 ? '' : 's'}</Alert.Title>
              <Alert.Description>{#each rest as w (w.kind + w.detail)}<div>{warningText(w)}</div>{/each}</Alert.Description>
            </Alert.Root>
          {/if}
          <details class="text-muted-foreground text-[12px]">
            <summary class="w-fit cursor-pointer select-none">Technical details</summary>
            <dl class="mt-1 grid grid-cols-[7rem_1fr] gap-x-3">
              <dt>Written</dt><dd class="min-w-0"><PathText path={rep.target} /></dd>
              <dt>Backup</dt><dd class="mono">{rep.backup ?? 'none needed'}</dd>
            </dl>
          </details>
        {/if}
      </div>
    </li>
  {/each}
</ul>
{/if}

{#if phase === 'failed' && error}
  <ErrorState title="Apply stopped" {error} {onretry} />
{:else if phase === 'failed'}
  <div><Button variant="outline" size="sm" onclick={onretry}>Try again</Button></div>
{/if}

{#if phase === 'done' && strings && hooksKnown}
  <section aria-labelledby="automate-title" class="bg-card/80 grid gap-2 rounded-lg border p-3">
    <h3 id="automate-title" class="font-semibold">Keep it current automatically</h3>
    {#if lug}
      <p class="text-muted-foreground">
        After a game patch the text needs one re-apply. Add this to your LUG Helper pre-launch and post-exit scripts (or let Settings > Game > Launch hooks install them):
      </p>
      <pre class="bg-background mono overflow-x-auto rounded-md border p-2"><code>{snippet}</code></pre>
      <p class="text-muted-foreground text-[12px]">It does nothing when everything is up to date, never blocks the launch for more than 60 seconds, and only touches the channels you set up here.</p>
    {:else}
      <p class="text-muted-foreground" data-testid="automate-app">
        After a game patch the text needs one re-apply. Each time StarOrg Codex opens it checks every channel you set up against the game's build; when the game was updated,
        Home says so and offers <span class="text-foreground font-medium">Re-apply for the new build</span>. So after a patch: open StarOrg Codex and press Re-apply.
      </p>
    {/if}
  </section>
{/if}
