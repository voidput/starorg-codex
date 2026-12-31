<script module lang="ts">
  import type { NavDest as Dest } from '@/lib/contract/nav';
  /** The last destination this window saw: only this page picks one. Kept while another page is open. */
  let last = $state.raw<Dest | null>(null);
</script>

<script lang="ts">
  /**
   * The live guidance on the Navigation page (docs/plans/specs/nav-game-overlay.md, "How the guidance
   * works"): where to, what to do now, the turn, distance, time, speed and height, "I am here" and the
   * corrections. Asked for once a second while the page is seen; Rust does the work.
   */
  import { untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { toContractError } from '@/lib/contract/client';
  import { navApi, type NavDest, type NavLive } from '@/lib/contract/nav';
  import { GUIDE, arrivedPlace, correctionText, fixText } from '@/lib/daylight';
  import { bearingWords, climbText, etaText, stepWords, turnText } from '@/lib/designer/nav';
  import { distanceText } from '@/lib/designer/values';
  import { app } from '@/lib/stores/app.svelte';
  import { NAV_PLUGIN, pluginAnchor } from '@/lib/plugins';

  const POLL_MS = 1000;
  let live = $state.raw<NavLive | null>(null);
  let error = $state<string | null>(null);
  let asked = 0;
  let pressed = 0;

  /** `quiet`: the page's own asking, whose answer a newer press overtakes. */
  async function run(ask: () => Promise<NavLive>, quiet = false) {
    const mine = ++asked;
    const press = quiet ? 0 : ++pressed;
    if (!quiet) error = null;
    try {
      const v = await ask();
      if (v.dest) last = v.dest;
      if (mine === asked) live = v;
    } catch (e) {
      if (press && press === pressed) error = toContractError(e).message;
    }
  }
  /** Guide to this place. */
  export const go = (dest: NavDest) => run(() => navApi.go(dest));
  /** A pasted `/showlocation` line. */
  export const fix = (text: string, body: string) => run(() => navApi.fix(text, body));

  let busy = false;
  async function poll() {
    if (busy || document.visibilityState !== 'visible') return;
    busy = true;
    await run(navApi.live, true);
    busy = false;
  }
  $effect(() => {
    untrack(() => void poll());
    const t = setInterval(() => void poll(), POLL_MS);
    return () => clearInterval(t);
  });

  function settings() {
    app.settingsSection = pluginAnchor(NAV_PLUGIN);
    app.go('settings');
  }

  const about = $derived(live?.you && live.you.quality !== 'fix' ? '≈' : '');
  const words = $derived(!live ? null : live.step === 'pick' ? { head: live.you ? 'Where to?' : 'Pick a destination', note: GUIDE.pick } : stepWords(live.step, live.dest?.name ?? null, live.dest_body_name));
  const facts = $derived.by(() => {
    const w = live?.way;
    if (!live || !w) return [];
    const out: [string, string][] = [['Distance', `${about}${distanceText(w.distance)}`]];
    if (w.turn !== null && live.step === 'fly' && w.bearing !== null) out.push(['Compass', `${about}${bearingWords(w.bearing)}`]);
    if (w.eta !== null) out.push(['Time to arrive', `${about}${etaText(w.eta)}`]);
    if (live.speed !== null) out.push(['Speed', `${Math.round(live.speed)} m/s`]);
    out.push(['Height', Math.abs(w.climb) < 10 ? climbText(w.climb) : `${about}${climbText(w.climb)}`]);
    return out;
  });
  const head = $derived.by(() => {
    const w = live?.way;
    if (words) return words.head;
    if (!w) return '';
    return w.turn !== null ? turnText(w.turn, !!about) : w.bearing !== null ? `Fly ${about}${bearingWords(w.bearing)}` : 'Overhead';
  });
  /** Where "I am here" is offered: the destination, or the place just arrived at. */
  const place = $derived(live ? (live.dest ?? arrivedPlace(live, last)) : null);
  const corrections = $derived(Array.isArray(live?.corrections) ? live.corrections : []);
</script>

{#if live}
  <section class="bg-card grid gap-2.5 rounded-lg border px-3 py-2.5" aria-label="Guidance" data-nav-step={live.step} data-nav-clipboard={live.clipboard}>
    <div class="flex items-start gap-2.5">
      <div class="min-w-0 flex-1">
        {#if !live.dest && live.arrived}
          <p class="text-success text-[12.5px] break-words" role="status">Arrived at {live.arrived}</p>
          {#if !place}<p class="text-muted-foreground text-[12.5px]">To correct the position here, pick the place again and press I am here.</p>{/if}
        {/if}
        {#if live.dest}<p class="text-muted-foreground text-[12.5px] break-words">To {live.dest.name}{live.dest_body_name ? `, ${live.dest_body_name}` : ''}</p>{/if}
        <h2 class="text-[20px] leading-tight font-semibold tabular-nums">{head}</h2>
        {#if words?.note && live.step !== 'arrived'}<p class="text-muted-foreground text-[12.5px]">{words.note}</p>{/if}
      </div>
      {#if live.dest}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => void run(() => navApi.go(null))}>End guidance</Button>{/if}
    </div>

    {#if facts.length}
      <dl class="flex flex-wrap gap-x-6 gap-y-1.5 text-[13px]">
        {#each facts as [k, v] (k)}<div><dt class="text-muted-foreground text-[12px]">{k}</dt><dd class="font-semibold tabular-nums">{v}</dd></div>{/each}
      </dl>
    {/if}

    {#if live.lost || live.nowhere}<p class="text-warning text-[12.5px]" role="status">{live.nowhere ? GUIDE.nowhere : live.lost === 'jump' ? GUIDE.jump : GUIDE.respawn}</p>{/if}
    {#if live.you}
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-[12.5px]">
        <p class="text-muted-foreground">{fixText(live.you.fix_ms, live.you.quality, live.at_ms)}, on {live.you.body_name}.</p>
        <Button size="xs" variant="ghost" class="pointer-coarse:min-h-11" onclick={() => void run(navApi.forgetPosition)}>Forget it</Button>
      </div>
    {/if}
    {#if place}
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-describedby="nav-here" disabled={live.you?.quality !== 'fix' || live.you.body !== place.body} onclick={() => place && void run(() => navApi.here(place!))}>I am here</Button>
        <p id="nav-here" class="text-muted-foreground min-w-0 flex-1 basis-60 text-[12.5px]">{GUIDE.here}</p>
      </div>
    {/if}
    {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}

    {#if corrections.length}
      <ul class="grid gap-1 text-[12.5px]" aria-label="Corrections">
        {#each corrections as c (c.body)}
          <li class="flex items-center gap-1">Your correction for {c.body_name}: {correctionText(c.degrees)}<Button size="icon-xs" variant="ghost" class="pointer-coarse:size-11" aria-label="Remove the correction for {c.body_name}" onclick={() => void run(() => navApi.forgetCorrection(c.body))}><X aria-hidden="true" /></Button></li>
        {/each}
      </ul>
    {/if}

    <p class="text-muted-foreground text-[12.5px]">
      {GUIDE.clipboard[live.clipboard]}
      {#if live.dest && live.heading === null}{' '}{GUIDE.telemetry}{/if}
      <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={settings}>Navigation settings</Button>
    </p>
  </section>
{/if}
