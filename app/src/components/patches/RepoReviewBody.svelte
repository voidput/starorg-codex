<script lang="ts">
  /**
   * What a review of a patch repository shows (spec patch-repos, Download and integrity): the
   * count line, then New / Changed / Removed patches with every field and every entry, the
   * patches whose default changed and the files that could not be read. Hides nothing: long
   * text wraps, it is never cut. A guard (`expect_sha256`) reads yes / no / added / changed /
   * dropped; a dropped guard is highlighted, since that entry then writes without checking the
   * game's text first. Every text here comes from the repository and is shown as plain text.
   */
  import type { RepoFieldChange, RepoPatchDiff, RepoReview } from '@/lib/contract/types';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { fmtDateTime } from '@/lib/format';
  import { countLine, guardWord, hasGuardField, reviewSections } from '@/lib/patchrepos';

  let { review }: { review: RepoReview } = $props();

  const d = $derived(review.diff);
  const sections = $derived(reviewSections(d));
  const defaults = $derived(Array.isArray(d.defaults) ? d.defaults : []);
  const unreadable = $derived(Array.isArray(d.unreadable) ? d.unreadable : []);
  const FIELD: Record<string, string> = {
    key: 'Key',
    op: 'Change',
    value: 'Text',
    find: 'Find',
    from: 'From key',
    from_part: 'Part',
    separator: 'Separator',
    requires: 'Requires',
    optional: 'Optional',
    expect_sha256: 'Guard',
    title: 'Title',
    description: 'Description',
    reference: 'Reference',
    builds: 'Builds',
    revision: 'Revision',
  };
  const label = (f: string) => FIELD[f] ?? f;
  const GUARD = { yes: 'guard: yes', no: 'guard: no', added: 'guard: added', changed: 'guard: changed', dropped: 'guard: dropped' } as const;
</script>

{#snippet value(v: string | null)}
  {#if v === null}<span class="text-muted-foreground italic">not set</span>{:else}<span class="mono break-all whitespace-pre-wrap">{v}</span>{/if}
{/snippet}

{#snippet change(f: RepoFieldChange, kind: RepoPatchDiff['kind'])}
  {#if f.field === 'expect_sha256'}
    {@const g = guardWord(f, kind)}
    <li class="grid gap-0.5">
      <span class="flex flex-wrap items-center gap-2">
        <span class="text-muted-foreground">{label(f.field)}</span>
        <ToneBadge tone={g === 'dropped' ? 'warning' : 'muted'} label={GUARD[g]} hint={g === 'dropped' ? 'This entry no longer checks the game text before it writes.' : undefined} />
      </span>
      {#if kind === 'changed'}<span class="text-[12px]">{@render value(f.old)} → {@render value(f.new)}</span>{:else}<span class="text-[12px]">{@render value(kind === 'removed' ? f.old : f.new)}</span>{/if}
    </li>
  {:else}
    <li class="grid gap-0.5">
      <span class="text-muted-foreground">{label(f.field)}</span>
      {#if kind === 'changed'}
        <span class="grid gap-0.5 text-[12.5px]"><span><span class="text-muted-foreground">Before:</span> {@render value(f.old)}</span><span><span class="text-muted-foreground">After:</span> {@render value(f.new)}</span></span>
      {:else}
        <span class="text-[12.5px]">{@render value(kind === 'removed' ? f.old : f.new)}</span>
      {/if}
    </li>
  {/if}
{/snippet}

<div class="grid gap-3">
  <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-[12.5px]">
    <dt class="text-muted-foreground">Address</dt>
    <dd class="mono break-all">{review.url}</dd>
    <dt class="text-muted-foreground">Version</dt>
    <dd><span class="mono">{review.commit.slice(0, 12)}</span>{#if review.date}{' · '}{fmtDateTime(review.date)}{/if}</dd>
    {#if review.declared_name}
      <dt class="text-muted-foreground">Calls itself</dt>
      <dd class="break-words">“{review.declared_name}”</dd>
    {/if}
    {#if review.description}
      <dt class="text-muted-foreground">Description</dt>
      <dd class="break-words">{review.description}</dd>
    {/if}
  </dl>
  <p class="font-medium" aria-live="polite">{countLine(d)}</p>
  {#each sections as s (s.id)}
    <section class="grid gap-2" aria-labelledby="review-{s.id}">
      <h3 id="review-{s.id}" class="text-[13px] font-semibold">{s.title} ({s.patches.length})</h3>
      {#each s.patches as p (p.id)}
        <article class="grid gap-2 rounded-lg border p-3" aria-label={`${s.title}: ${p.title || p.id}`}>
          <div class="flex flex-wrap items-baseline gap-x-2 gap-y-1">
            <span class="font-medium break-words">{p.title || p.id}</span>
            <span class="mono text-muted-foreground text-[11px]">{p.id}</span>
            <span class="text-muted-foreground text-[12px]">{p.builds}</span>
            {#if !p.default_on}<ToneBadge tone="muted" label="Off by default" />{/if}
          </div>
          {#if p.fields.length}
            <ul class="grid gap-1.5 text-[12.5px]" aria-label="Patch fields">
              {#each p.fields as f (f.field)}{@render change(f, p.kind)}{/each}
            </ul>
          {/if}
          {#each p.entries as e (e.entry)}
            <div class="bg-background/60 grid gap-1.5 rounded-md border p-2">
              <div class="flex flex-wrap items-baseline gap-2 text-[12px]">
                <span class="mono break-all">{e.key}</span>
                <span class="text-muted-foreground">{e.op}</span>
                <span class="mono text-muted-foreground text-[11px]">{e.entry}</span>
                {#if p.kind === 'new' && !hasGuardField(e.fields)}<ToneBadge tone="muted" label={GUARD.no} />{/if}
              </div>
              <ul class="grid gap-1.5 text-[12.5px]">
                {#each e.fields.filter((f) => p.kind === 'changed' || (f.field !== 'key' && f.field !== 'op')) as f (f.field)}{@render change(f, p.kind)}{/each}
              </ul>
            </div>
          {/each}
        </article>
      {/each}
    </section>
  {/each}
  {#if defaults.length}
    <section class="grid gap-1" aria-labelledby="review-defaults">
      <h3 id="review-defaults" class="text-[13px] font-semibold">Default changed ({defaults.length})</h3>
      <ul class="grid gap-0.5 text-[12.5px]">
        {#each defaults as c (c.id)}<li><span class="mono">{c.id}</span>: now {c.on ? 'on' : 'off'} by default</li>{/each}
      </ul>
    </section>
  {/if}
  {#if unreadable.length}
    <section class="grid gap-1" aria-labelledby="review-unreadable">
      <h3 id="review-unreadable" class="text-[13px] font-semibold">Could not be read ({unreadable.length})</h3>
      <p class="text-muted-foreground text-[12px]">These files do not apply; the others do. A file that needs a newer app version is not accepted with this review: after you update the app, it waits for its own review before it can apply.</p>
      <ul class="grid gap-0.5 text-[12.5px]">
        {#each unreadable as u (u.name)}<li><span class="mono break-all">{u.name}</span>: <span class="break-words">{u.error}</span></li>{/each}
      </ul>
    </section>
  {/if}
</div>
