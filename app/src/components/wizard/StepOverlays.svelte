<script lang="ts">
  /** Overlays and phone: one section for each that is ticked, with what it needs, what it does and what is left to do afterwards. */
  import { Badge } from '@/components/ui/badge';
  import SelectField from '@/components/common/SelectField.svelte';
  import { desktopLine } from '@/lib/gameOverlayCard';
  import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
  import type { Draft } from './draft.svelte';
  import { COPY, active, overlayChoice, type Facts } from './features';
  import type { SetupState } from './setupState.svelte';

  let { draft, facts, setup }: { draft: Draft; facts: Facts; setup: SetupState } = $props();

  const g = $derived(facts.gameOverlay);
  const c = $derived(overlayChoice(draft, facts));
  const designs = $derived(g ? [...g.designs.map((d) => ({ id: d.id, label: d.name })), ...(g.room ? g.ready.map((d) => ({ id: COPY + d.id, label: `Add a copy of ${d.name}` })) : [])] : []);
  const desk = $derived(desktopLine(gameOverlay.status?.route ?? null));
</script>

<div class="grid max-w-3xl gap-4">
  {#if active(draft, facts, 'gameOverlay')}
    <section class="bg-card/80 grid gap-3 rounded-lg border p-3" aria-labelledby="ov-game">
      <h3 id="ov-game" class="flex flex-wrap items-center gap-2 font-semibold">Overlay over the game <Badge variant="muted">Experimental</Badge></h3>
      <p class="text-muted-foreground">Shows one of your overlays on top of the game while it runs. Experimental: some desktops cannot show it over a fullscreen game. One screen only; use Screens and MFDs for the others.</p>
      <div class="grid gap-2 sm:grid-cols-[6rem_minmax(0,1fr)] sm:items-center">
        <label for="ov-design">Overlay</label>
        <SelectField id="ov-design" ariaLabel="Overlay" options={designs} value={c.design} placeholder="No overlay to show" onchange={(v) => (draft.gameOverlay.design = v)} class="w-full max-w-96" />
        <label for="ov-screen">Screen</label>
        <SelectField id="ov-screen" ariaLabel="Screen" options={setup.overlayScreens(c.monitor)} value={c.monitor} onchange={(v) => (draft.gameOverlay.monitor = v)} class="w-full max-w-96" />
      </div>
      {#if desk}<p class="text-muted-foreground text-[12.5px]">{desk}</p>{/if}
      <p class="text-muted-foreground text-[12.5px]">It comes and goes with the game by itself.</p>
    </section>
  {/if}
  {#if active(draft, facts, 'streamOverlay')}
    <section class="bg-card/80 grid gap-2 rounded-lg border p-3" aria-labelledby="ov-obs">
      <h3 id="ov-obs" class="font-semibold">Overlay for streaming (OBS)</h3>
      <p class="text-muted-foreground">Serves your overlay as a page on this PC only (127.0.0.1). Setup turns it on; you add the browser source in OBS afterwards. OBS must run on this PC.</p>
    </section>
  {/if}
  {#if active(draft, facts, 'phone')}
    <section class="bg-card/80 grid gap-2 rounded-lg border p-3" aria-labelledby="ov-phone">
      <h3 id="ov-phone" class="font-semibold">Phone or tablet</h3>
      <p class="text-muted-foreground">Turns on LAN view: this PC answers on your home network, and only devices you pair can see the live data. You pair a device afterwards with a code.</p>
    </section>
  {/if}
</div>
