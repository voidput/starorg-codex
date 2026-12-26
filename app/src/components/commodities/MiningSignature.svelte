<script lang="ts">
  /**
   * The Mining tab's signature lookup: type the RS number the scanner shows, get the rocks it can
   * be, how many of them (a cluster shows the sum) and the ores they can hold; when nothing adds
   * up, the closest, nearest first. The answer is the MCP tool `scan_signature`'s
   * (`starorg_gamedata::query::mined::scan_lookup`), from the build's cached mining spawns.
   *
   * Enter or the button looks it up; the field is a numeric keypad on touch, and the last few
   * lookups of this session are one tap away (lib/stores/miningScan.svelte.ts).
   */
  import { untrack } from 'svelte';
  import Radar from '@lucide/svelte/icons/radar';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { api, toContractError } from '@/lib/contract/client';
  import type { MiningScan } from '@/lib/contract/types';
  import { kindLabel, parseSignature, scanMatchText, SIGNATURE_MAX } from '@/lib/mining';
  import { app } from '@/lib/stores/app.svelte';
  import { miningScan } from '@/lib/stores/miningScan.svelte';
  import { miningTargets } from '@/lib/stores/miningTargets.svelte';
  import { targetFor } from '@/lib/miningTargets';
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import { int } from '@/lib/format';

  /** Matches shown before "Show all". */
  /** The ore targets a match can hold, named as the scan names them. */
  const targets = $derived(miningTargets.of(app.targetKey));
  const targetsIn = (holds: readonly string[]) => (targets.length ? holds.filter((h) => targetFor(targets, h) !== null) : []);
  const FIRST = 6;

  let typed = $state(miningScan.asked === null ? '' : String(miningScan.asked));
  let problem = $state<string | null>(null);
  let scan = $state.raw<MiningScan | null>(null);
  let error = $state<string | null>(null);
  let all = $state(false);
  let field = $state<HTMLInputElement | null>(null);

  function submit(e: SubmitEvent) {
    e.preventDefault();
    const n = parseSignature(typed);
    if (n === null) {
      problem = typed.trim() ? `Type a whole number from 1 to ${int(SIGNATURE_MAX)}, as the scanner shows it.` : 'Type the number the scanner shows.';
      return;
    }
    ask(n);
    // Ready for the next number: typing replaces this one.
    field?.select();
  }
  function ask(n: number) {
    problem = null;
    typed = String(n);
    miningScan.ask(n);
  }

  // The answer for the number asked, again when the channel or its game data changes; an answer
  // for a number no longer asked is dropped.
  $effect(() => {
    void app.rev;
    void miningScan.asks;
    const key = app.targetKey;
    const n = miningScan.asked;
    if (n === null) return;
    let stale = false;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    api
      .miningScan(key ? target : null, n)
      .then((r) => {
        if (stale) return;
        if (r.signature !== untrack(() => scan?.signature)) all = false;
        scan = r;
        error = null;
      })
      .catch((e) => {
        if (stale) return;
        scan = null;
        error = toContractError(e).message;
      });
    return () => (stale = true);
  });

  const matches = $derived(Array.isArray(scan?.matches) ? scan.matches : []);
  const shown = $derived(all ? matches : matches.slice(0, FIRST));
  const others = $derived(miningScan.recent.filter((n) => n !== miningScan.asked));
  const headline = $derived.by(() => {
    if (!scan) return '';
    const n = int(scan.signature);
    if (scan.state !== 'ready') return 'The mining spawns of this build are not read yet: "Read game data" adds them.';
    if (!matches.length) return `${n}: this build has no rock signature to compare with.`;
    return scan.exact ? `${n} can be:` : `Nothing adds up to ${n}. The closest:`;
  });
</script>

<section class="bg-card grid gap-2.5 rounded-lg border p-3" aria-labelledby="signature-title">
  <form class="flex flex-wrap items-end gap-x-3 gap-y-2" onsubmit={submit} novalidate>
    <label class="grid gap-1">
      <span id="signature-title" class="text-[12.5px] font-medium">Scan signature</span>
      <Input
        bind:ref={field}
        bind:value={typed}
        class="mono h-11 w-40 text-[18px] tabular-nums md:text-[18px]"
        type="text"
        inputmode="numeric"
        enterkeyhint="search"
        autocomplete="off"
        maxlength={11}
        placeholder="e.g. 7170"
        aria-invalid={problem ? 'true' : undefined}
        aria-describedby={problem ? 'signature-problem' : 'signature-hint'}
        oninput={() => (problem = null)}
      />
    </label>
    <Button type="submit" class="h-11 px-4"><Radar aria-hidden="true" /> Look up</Button>
    {#if others.length}
      <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Lookups of this session">
        {#each others as n (n)}
          <Button type="button" variant="outline" class="mono h-11 min-w-11 px-3 tabular-nums" aria-label="Look up {n} again" onclick={() => ask(n)}>{int(n)}</Button>
        {/each}
      </div>
    {/if}
    {#if !scan && !error}<p id="signature-hint" class="text-muted-foreground min-w-0 basis-60 flex-1 text-[12px]">The number over a rock or cluster when you scan it: which rock it can be, how many, and what it can hold.</p>{/if}
  </form>
  {#if problem}<p id="signature-problem" class="text-destructive text-[12px]" role="alert">{problem}</p>{/if}
  {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}
  {#if scan}
    <div class="grid gap-1.5">
      <p class="text-[13px]" role="status">{headline}</p>
      {#if shown.length}
        <ul class="grid gap-1.5 @min-[52rem]:grid-cols-2" aria-label="Rocks this signature can be">
          {#each shown as m, i (i)}
            {@const t = scanMatchText(m)}
            <li class="grid content-start gap-0.5 rounded-md border px-3 py-2">
              <div class="flex flex-wrap items-baseline gap-x-2">
                <span class="mono text-[17px] font-semibold tabular-nums">{t.count}</span>
                <span class="min-w-0 text-[14px] font-medium [overflow-wrap:anywhere]">{t.rock}</span>
              </div>
              <div class="text-muted-foreground flex flex-wrap gap-x-2 text-[12px]">
                {#if m.tier}<span>{m.tier}</span>{/if}
                {#if m.kind}<span>{kindLabel(m.kind)}-mined</span>{/if}
                {#if m.site}<span>{m.site === 'asteroid' ? 'Asteroid' : 'On the ground'}</span>{/if}
                <span class="mono tabular-nums">{t.sum}</span>
                {#if t.off}<span class="text-warning">{t.off}</span>{/if}
              </div>
              {#if t.holds}<p class="text-[12.5px]"><span class="text-muted-foreground">Can hold</span> {t.holds}</p>{/if}
              {#if targetsIn(m.holds).length}<p class="text-primary flex items-center gap-1 text-[12.5px]"><Crosshair class="size-3" aria-hidden="true" /> Target: {targetsIn(m.holds).join(', ')}</p>{/if}
            </li>
          {/each}
        </ul>
        {#if matches.length > FIRST}
          <Button variant="ghost" size="sm" class="justify-self-start" onclick={() => (all = !all)}>{all ? 'Show fewer' : `Show all ${matches.length}`}</Button>
        {/if}
        <p class="text-muted-foreground text-[11.5px]">A cluster shows the sum of its rocks, so one number can fit several rocks.</p>
      {/if}
    </div>
  {/if}
</section>
