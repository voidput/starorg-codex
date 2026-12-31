<script lang="ts">
  /**
   * Review: every change "Set up" makes; with game text its own review (ReviewStrings.svelte: the
   * dry run and the "Back up and replace" tick); then one row for each other part that is on or
   * changes here, with a way back to its step, and how it all starts in one sentence.
   */
  import Pencil from '@lucide/svelte/icons/pencil';
  import { Badge } from '@/components/ui/badge';
  import { Button } from '@/components/ui/button';
  import type { InstallSummary, SetupPlan } from '@/lib/contract/types';
  import { updates } from '@/lib/stores/update.svelte';
  import { storeManaged } from '@/lib/update';
  import { prefsSummary, type Draft, type StepId } from './draft.svelte';
  import { windowWords } from './screens';
  import { FEATURES, FEATURE_TEXT, FIRST_STEP, active, chainOf, changes, cockpitChoice, moreName, overlayChoice, overlayName, screensChoice, teleMode, teleTarget, wants, wantsMore, type Facts, type FeatureId } from './features';
  import ReviewStrings from './ReviewStrings.svelte';

  let { draft, facts, steps, install, onedit, plan = $bindable(null) }: { draft: Draft; facts: Facts; steps: readonly StepId[]; install: InstallSummary | null; onedit: (s: StepId) => void; plan?: SetupPlan | null } = $props();

  const list = $derived(changes(draft, facts));
  const strings = $derived(active(draft, facts, 'strings'));
  const prefRows = $derived(draft.prefs && steps.includes('prefs') && draft.visited.includes('prefs') ? prefsSummary(draft.prefs, storeManaged(updates.status)) : []);

  function detail(id: FeatureId): string {
    if (!wants(draft, facts, id)) return id === 'screens' && !facts.auto.open ? 'Not opened with the game. Saved display sets stay.' : 'Turned off.';
    if (!active(draft, facts, id)) return 'On, as it is now.';
    if (id === 'telemetry') {
      const t = teleTarget(draft, facts);
      return `${t?.channel ?? 'No channel'}, ${teleMode(draft, facts) === 'actions' ? 'metrics and actions' : 'metrics only'}. Cockpit: ${facts.nameOf(cockpitChoice(draft, facts)) ?? 'the chosen one'}.`;
    }
    if (id === 'screens') {
      const c = screensChoice(draft, facts);
      return c.next ? `${c.next.name.trim()}: ${windowWords(c.next.entries, facts.monitors, facts.nameOf).join(', ') || 'no screen ticked'}.` : 'Your saved display sets, as they are.';
    }
    if (id === 'gameOverlay') {
      const c = overlayChoice(draft, facts);
      return `${overlayName(c.design, facts)} on ${facts.gameOverlay?.screenWords(c.monitor) ?? 'the main screen'}, while the game runs.`;
    }
    if (id === 'streamOverlay') return 'Served on this PC. You add it to OBS afterwards.';
    return 'LAN view on. You pair a device afterwards.';
  }
  const rows = $derived(
    FEATURES.filter((id) => id !== 'strings' && facts.has[id] && (wants(draft, facts, id) || facts.on[id]) && (!draft.only || active(draft, facts, id) || !wants(draft, facts, id))).map((id) => {
      const step = steps.includes(FIRST_STEP[id]) && active(draft, facts, id) ? FIRST_STEP[id] : steps.includes('features') ? ('features' as const) : null;
      return { id, step, name: FEATURE_TEXT[id].name, experimental: !!FEATURE_TEXT[id].experimental, text: detail(id) };
    }),
  );
  const more = $derived(draft.only ? [] : facts.more.filter((r) => wantsMore(draft, facts, r.id) || r.on));
</script>

{#snippet row(name: string, text: string, step: StepId | null, experimental = false)}
  <div class="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-x-3 gap-y-0.5 px-3 py-2 sm:grid-cols-[13rem_minmax(0,1fr)_auto]">
    <dt class="text-muted-foreground flex flex-wrap items-center gap-x-2 max-sm:col-span-2">{name}{#if experimental}<Badge variant="muted">Experimental</Badge>{/if}</dt>
    <dd class="min-w-0">{text}</dd>
    {#if step}{@const to = step}<Button variant="ghost" size="xs" onclick={() => onedit(to)} aria-label="Change {name}"><Pencil aria-hidden="true" /> Change</Button>{/if}
  </div>
{/snippet}

<section aria-labelledby="does-title" class="border-primary/40 bg-primary/5 grid gap-2 rounded-lg border p-3" data-testid="review-changes">
  <h3 id="does-title" class="font-semibold">What Set up will do</h3>
  {#if list.length}
    <ol class="grid list-decimal gap-1 pl-5">{#each list as c (c.id)}<li>{c.text}</li>{/each}</ol>
  {:else}
    <p>Nothing to change.</p>
  {/if}
</section>

{#if strings && install}
  <section aria-labelledby="text-title" class="grid gap-2">
    <h3 id="text-title" class="eyebrow text-muted-foreground">Better game text</h3>
    <ReviewStrings {draft} {install} {onedit} canInstall={steps.includes('install')} bind:plan />
  </section>
{/if}

<section aria-labelledby="chosen-title" class="grid gap-2">
  <h3 id="chosen-title" class="eyebrow text-muted-foreground">Your setup</h3>
  <dl class="bg-card/80 divide-y rounded-lg border">
    {#if !strings && !draft.only && facts.on.strings}{@render row(FEATURE_TEXT.strings.name, wants(draft, facts, 'strings') ? 'On, as it is now.' : 'Applied game text stays. To take it out, use Remove changes on Home.', 'features')}{/if}
    {#each rows as r (r.id)}{@render row(r.name, r.text, r.step, r.experimental)}{/each}
    {#each more as r (r.id)}{@render row(moreName(r), wantsMore(draft, facts, r.id) ? (r.on ? 'On, as it is now.' : (r.setup ?? 'Turned on.')) : 'Turned off.', 'features', !!r.experimental)}{/each}
    {#each prefRows as p (p.label)}{@render row(p.label, p.value, 'prefs')}{/each}
    {@render row('Starting up', chainOf(draft, facts), steps.includes('startup') ? 'startup' : null)}
  </dl>
  {#if !draft.only}<p class="text-muted-foreground text-[12.5px]">More plugins: Settings &gt; Add-ons &gt; Plugins.</p>{/if}
</section>
