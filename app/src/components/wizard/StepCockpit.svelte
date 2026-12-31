<script lang="ts">
  /** The cockpit on the Live telemetry page: what the player does most suggests one; the saved choice stays picked until another is. */
  import { Badge } from '@/components/ui/badge';
  import { Button } from '@/components/ui/button';
  import { readyDesigns } from '@/lib/stores/readyDesigns.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import CockpitPreview from './CockpitPreview.svelte';
  import type { Draft } from './draft.svelte';
  import { cockpitChoice, type Facts } from './features';
  import RadioCard from './RadioCard.svelte';
  import { ACTIVITIES, cockpitsFor, mainCockpit, type Activity } from './suggest';

  let { draft, facts }: { draft: Draft; facts: Facts } = $props();

  let all = $state(false);
  const activity = $derived<Activity>(draft.activity ?? 'all');
  const suggested = $derived(mainCockpit(activity));
  const chosen = $derived(cockpitChoice(draft, facts));
  const list = $derived.by(() => {
    const mine = designer.designs.map((d) => ({ id: d.id, name: d.name, about: 'One of your cockpits.' }));
    const every = [...readyDesigns(chosen).map((b) => ({ id: b.design.id, name: b.design.name, about: b.about })), ...mine];
    if (all) return every;
    const first = [...new Set([...(facts.mainCockpit ? [facts.mainCockpit] : []), ...cockpitsFor(activity), chosen])];
    return first.flatMap((id) => every.filter((x) => x.id === id));
  });
  const total = $derived(readyDesigns(chosen).length + designer.designs.length);
</script>

<fieldset class="max-w-6xl">
  <legend class="mb-2 font-semibold">What do you do most?</legend>
  <div class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,170px),1fr))] gap-2">
    {#each ACTIVITIES as a (a.id)}
      <RadioCard name="activity" value={a.id} group={activity} onselect={(v) => (draft.activity = v as Activity)}><span class="pr-6 font-medium">{a.label}</span></RadioCard>
    {/each}
  </div>
</fieldset>

<fieldset class="max-w-6xl">
  <legend class="mb-2 font-semibold">The cockpit on the Live telemetry page</legend>
  <div class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,225px),1fr))] gap-3">
    {#each list as c (c.id)}
      <RadioCard name="main-cockpit" value={c.id} group={chosen} onselect={(v) => (draft.mainCockpit = v)}>
        <span class="flex flex-wrap items-center gap-2 pr-6">
          <span class="font-semibold">{c.name}</span>
          {#if c.id === suggested}<Badge variant="info">Suggested</Badge>{/if}
          {#if c.id === facts.mainCockpit}<Badge variant="muted">Yours now</Badge>{/if}
        </span>
        <span class="text-muted-foreground text-[12.5px]">{c.about}</span>
        <span class="mt-auto pt-1"><CockpitPreview id={c.id} shape="wide" boxW={200} boxH={113} /></span>
      </RadioCard>
    {/each}
  </div>
</fieldset>
{#if !all && list.length < total}<div><Button variant="outline" size="sm" onclick={() => (all = true)}>Show all ({total})</Button></div>{/if}
<p class="text-muted-foreground">You can change it any time on the Live telemetry page, under Shown here.</p>
