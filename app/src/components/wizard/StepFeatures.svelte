<script lang="ts">
  /**
   * The first step: what the player wants to use, each with one plain line, the parts that need
   * Live telemetry indented under it. Ticking one ticks what it needs, unticking one unticks what
   * needs it, and both are said. Opened again it shows what is on now, with a way straight to
   * each part's own steps ("Change"). Nothing happens here before Review.
   */
  import { Badge } from '@/components/ui/badge';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { Draft } from './draft.svelte';
  import { TELEMETRY, type ExtraRow } from './extras';
  import { CHILDREN, FEATURE_TEXT, MORE_TEXT, OFF_TEXT, moreName, setMore, setWant, wants, wantsMore, type Facts, type FeatureId } from './features';

  let { draft, facts, onchange, onrecommended }: { draft: Draft; facts: Facts; /** "Change": go over a part that is on already. */ onchange: (id: FeatureId) => void; onrecommended: () => void } = $props();

  let note = $state('');
  const children = $derived(CHILDREN.filter((c) => facts.has[c]));
  const teleMore = $derived(facts.more.filter((r) => r.requires.includes(TELEMETRY)));
  const otherMore = $derived(facts.more.filter((r) => !r.requires.includes(TELEMETRY)));
  const tick = (id: FeatureId, on: boolean) => (note = setWant(draft, facts, id, on) ?? '');
  const tickMore = (id: string, on: boolean) => (note = setMore(draft, facts, id, on) ?? '');
</script>

{#snippet line(id: string, name: string, text: string, checked: boolean, now: boolean, experimental: boolean, off: string | null, set: (on: boolean) => void, change: (() => void) | null)}
  <div class="flex items-start gap-3 py-2" data-feature={id}>
    <Checkbox id="want-{id}" class="mt-0.5" {checked} onCheckedChange={(v) => set(v === true)} aria-describedby="want-{id}-text" />
    <div class="grid min-w-0 flex-1 gap-0.5">
      <span class="flex flex-wrap items-center gap-x-2 gap-y-1">
        <label for="want-{id}" class="cursor-pointer font-medium">{name}</label>
        {#if experimental}<Badge variant="muted">Experimental</Badge>{/if}
        {#if !facts.firstRun}<ToneBadge tone={now ? 'success' : 'muted'} label={now ? 'On' : 'Off'} />{/if}
      </span>
      <span id="want-{id}-text" class="text-muted-foreground text-[12.5px]">{text}{#if off && now && !checked}<span class="text-warning mt-0.5 block">{off}</span>{/if}</span>
    </div>
    {#if change && now && checked && !facts.firstRun}
      <Button variant="outline" size="xs" class="pointer-coarse:min-h-11" aria-label="Change {name}" onclick={change}>Change</Button>
    {/if}
  </div>
{/snippet}

{#snippet feature(id: FeatureId)}
  {@const t = FEATURE_TEXT[id]}
  {@render line(id, t.name, t.text, wants(draft, facts, id), facts.on[id], !!t.experimental, OFF_TEXT[id], (on) => tick(id, on), () => onchange(id))}
{/snippet}

{#snippet more(r: ExtraRow)}
  {@render line(r.id, moreName(r), MORE_TEXT[r.id]?.text ?? r.description, wantsMore(draft, facts, r.id), r.on, !!r.experimental, null, (on) => tickMore(r.id, on), null)}
{/snippet}

<p class="text-muted-foreground max-w-3xl">Tick what you want. Only those get set up. You can come back and change this at any time.</p>

<div class="bg-card/80 flex max-w-3xl flex-wrap items-center gap-x-4 gap-y-2 rounded-lg border p-3">
  <Button variant="outline" size="sm" onclick={onrecommended} aria-describedby="recommended-text">Use the recommended setup</Button>
  <p id="recommended-text" class="text-muted-foreground min-w-48 flex-1 text-[12.5px]">Better game text with the Recommended preset on your English channels. You see the review before anything is written.</p>
</div>

<fieldset class="grid max-w-3xl gap-1">
  <legend class="sr-only">What to use</legend>
  {@render feature('strings')}
  {#if facts.has.telemetry}
    <div class="border-t">
      {@render feature('telemetry')}
      {#if children.length || teleMore.length}
        <fieldset class="ml-2 border-l pl-4 sm:ml-7">
          <legend class="sr-only">These need Live telemetry</legend>
          {#each children as id (id)}{@render feature(id)}{/each}
          {#each teleMore as r (r.id)}{@render more(r)}{/each}
        </fieldset>
      {/if}
    </div>
  {/if}
  {#if otherMore.length}
    <fieldset class="border-t pt-2">
      <legend class="eyebrow text-muted-foreground float-left w-full">More</legend>
      <div class="clear-both">{#each otherMore as r (r.id)}{@render more(r)}{/each}</div>
    </fieldset>
  {/if}
</fieldset>

<p class="text-info text-[12.5px] empty:hidden" role="status" aria-live="polite" id="want-note">{note}</p>
