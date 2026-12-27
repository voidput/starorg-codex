<script lang="ts">
  /**
   * Navigation (the plugin Navigation, experimental): the regions or places of a planet or moon, in
   * light first, with the time left and the next day as a bar. Opens on Nyx I. The words and the
   * countdown are in lib/daylight.ts; Rust works out sunrise and sunset once per question.
   *
   * A place link (from StarOrg Lab or another site, opened or pasted) and a pasted /showlocation line
   * each get a card; with both on one body, the way between them. Go on a place or a link starts the live
   * guidance (components/nav/Guidance.svelte), which a pasted line feeds too. None of it is saved.
   */
  import { untrack } from 'svelte';
  import MapPin from '@lucide/svelte/icons/map-pin';
  import Moon from '@lucide/svelte/icons/moon';
  import Search from '@lucide/svelte/icons/search';
  import Sun from '@lucide/svelte/icons/sun';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import Guidance from '@/components/nav/Guidance.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { HOME_BODY, REGIONS, navApi, type NavDaylight, type NavSpot, type NavWay } from '@/lib/contract/nav';
  import { TEXT, bearingText, changeText, clock, groups, isPaste, leftText, localTime, metres, sortText, span, spotAt, ticks, type Spot } from '@/lib/daylight';
  import { app } from '@/lib/stores/app.svelte';

  /** The list counts in minutes. */
  const TICK_MS = 5_000;

  let body = $state(HOME_BODY);
  let what = $state(REGIONS);
  let text = $state('');
  let view = $state.raw<NavDaylight | null>(null);
  let error = $state<string | null>(null);
  let now = $state(Date.now());
  let place = $state.raw<NavSpot | null>(null);
  let you = $state.raw<NavSpot | null>(null);
  let way = $state.raw<NavWay | null>(null);
  let pasteError = $state<string | null>(null);
  let guide = $state<ReturnType<typeof Guidance>>();
  let top = $state<HTMLElement>();

  const lists = $derived(groups(view, now));
  const bodies = $derived(Array.isArray(view?.bodies) ? view.bodies : []);
  const kinds = $derived(Array.isArray(view?.kinds) ? view.kinds : []);
  const here = $derived(bodies.find((b) => b.id === view?.body));
  const day = $derived(view?.day_ms ?? 0);
  const marks = $derived(ticks(now, day));

  let seq = 0;
  async function load(b: string, w: string, t: string) {
    const mine = ++seq;
    try {
      const v = await navApi.daylight({ body: b, what: w, text: t });
      if (mine !== seq) return;
      view = v;
      error = null;
      now = Date.now();
      // The other body has no regions, or no place of this kind.
      if (!t && !v.kinds.some((k) => k.id === w) && v.kinds[0]) what = v.kinds[0].id;
    } catch (e) {
      if (mine === seq) error = toContractError(e).message;
    }
  }
  let reads = 0;
  /** `typed`: put in the box by the player, not by an opened link, which must not say where they are. */
  async function read(t: string, typed: boolean) {
    const mine = ++reads;
    pasteError = null;
    try {
      const s = await navApi.read(t, body);
      if (mine !== reads) return;
      if (s.here) {
        you = s;
        if (typed) void guide?.fix(t, s.body);
      } else place = s;
      body = s.body;
      now = Date.now();
      way = null;
      if (you && place && you.body === place.body) {
        const w = await navApi.way(you, place);
        if (mine === reads) way = w;
      }
    } catch (e) {
      if (mine === reads) pasteError = toContractError(e).message;
    }
  }
  let opened = '';
  /** A place link opened outside the app, or `open/navigation?q=`: the same as typing it here. */
  $effect(() => {
    const q = app.takeOpenSearch('nav');
    if (q) untrack(() => (text = opened = q));
  });
  $effect(() => {
    if (!isPaste(text)) return;
    const t = text;
    untrack(() => {
      text = '';
      void read(t, t !== opened);
      opened = '';
    });
  });
  function start(b: string, name: string, loc: [number, number, number]) {
    void guide?.go({ body: b, name, loc });
    top?.scrollIntoView({ block: 'nearest' });
  }
  function drop(s: NavSpot) {
    reads++;
    way = null;
    if (s.here) you = null;
    else place = null;
  }

  $effect(() => {
    if (isPaste(text)) return;
    const [b, w, t] = [body, what, Array.from(text.trim()).slice(0, 80).join('')];
    const wait = setTimeout(() => untrack(() => void load(b, w, t)), t ? 150 : 0);
    return () => clearTimeout(wait);
  });
  $effect(() => {
    const tick = setInterval(() => (now = Date.now()), TICK_MS);
    return () => clearInterval(tick);
  });
</script>

<svelte:document onvisibilitychange={() => (now = Date.now())} />

{#snippet bar(s: Spot)}
  <div class="bg-muted relative h-2.5 overflow-hidden rounded-full border" aria-hidden="true">
    {#each s.lit as [from, to] (from)}
      <span class="bg-warning absolute inset-y-0" style="left: {from * 100}%; width: {(to - from) * 100}%"></span>
    {/each}
  </div>
{/snippet}

{#snippet list(title: string, note: string, rows: Spot[], lit: boolean)}
  {#if rows.length}
    <section class="bg-card rounded-lg border" aria-label={title} data-daylight={lit ? 'light' : 'dark'}>
      <div class="flex items-end gap-4 border-b px-3 py-2">
        <h2 class="flex flex-1 items-baseline gap-2 text-[14px] font-semibold">{title}<span class="text-muted-foreground text-[12px] font-normal">{note}</span></h2>
        <div class="text-muted-foreground relative hidden h-4 w-[44%] text-[11px] tabular-nums md:block" aria-hidden="true">
          <span class="absolute left-0">Now</span>
          {#each marks.filter((m) => m.share > 0.12) as m (m.label)}<span class="absolute -translate-x-1/2 whitespace-nowrap" style="left: {m.share * 100}%">{m.label}</span>{/each}
        </div>
      </div>
      <ul>
        {#each rows as s, i (`${s.name}/${s.lat}/${s.lon}/${i}`)}
          <li class="grid items-center gap-x-4 gap-y-1.5 border-b px-3 py-2 last:border-b-0 md:grid-cols-[1fr_44%]">
            <div class="flex min-w-0 items-center gap-2.5">
              {#if s.light}<Sun class="text-warning size-4.5 shrink-0" aria-hidden="true" />{:else}<Moon class="text-muted-foreground size-4.5 shrink-0" aria-hidden="true" />{/if}
              <div class="min-w-0 flex-1">
                <p class="truncate text-[13px] font-medium" title={s.name}>{s.name}</p>
                <p class="text-muted-foreground truncate text-[12px]" title={s.near || undefined}>{sortText(s.sort)}, {localTime(s, view?.at_ms ?? now, now, day)} local{s.near ? `, ${s.near}` : ''}</p>
              </div>
              <div class="shrink-0 text-right">
                <p class="text-[13px] font-semibold tabular-nums">{leftText(s)}</p>
                <p class="text-muted-foreground text-[12px] tabular-nums">{changeText(s)}</p>
              </div>
              <Button size="xs" variant="outline" class="pointer-coarse:min-h-11 pointer-coarse:min-w-11" aria-label="Go to {s.name}" onclick={() => view && start(view.body, s.name, s.loc)}>Go</Button>
            </div>
            {@render bar(s)}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
{/snippet}

{#snippet card(v: NavSpot)}
  {const s = $derived(spotAt(v.row, now, v.day_ms))}
  <section class="bg-card grid gap-2 rounded-lg border px-3 py-2.5" aria-label={v.here ? 'Where you were' : v.row.name} data-nav-spot={v.here ? 'here' : 'place'}>
    <div class="flex items-start gap-2.5">
      {#if v.here}<MapPin class="text-info mt-0.5 size-4.5 shrink-0" aria-hidden="true" />{:else if s.light}<Sun class="text-warning mt-0.5 size-4.5 shrink-0" aria-hidden="true" />{:else}<Moon class="text-muted-foreground mt-0.5 size-4.5 shrink-0" aria-hidden="true" />{/if}
      <div class="min-w-0 flex-1">
        <h2 class="text-[14px] font-semibold break-words">{v.here ? `You, at ${clock(v.at_ms)}` : v.row.name}</h2>
        <p class="text-muted-foreground text-[12px] tabular-nums">{v.body_name}, {v.row.lat.toFixed(2)}, {v.row.lon.toFixed(2)}, {localTime(v.row, v.at_ms, now, v.day_ms)} local</p>
      </div>
      {#if !v.here}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-label="Go to {v.row.name}" onclick={() => start(v.body, v.row.name, v.loc)}>Go</Button>{/if}
      <Button size="icon-sm" variant="ghost" class="pointer-coarse:size-11" aria-label={v.here ? 'Remove your position' : `Remove ${v.row.name}`} onclick={() => drop(v)}><X aria-hidden="true" /></Button>
    </div>
    <p class="text-[13px]"><strong class="font-semibold">{leftText(s)}</strong>{#if s.at !== null}<span class="text-muted-foreground">, {changeText(s).toLowerCase()}</span>{/if}</p>
    {@render bar(s)}
  </section>
{/snippet}

<div class="grid max-w-[1100px] gap-3" data-nav={view?.body}>
  <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.about}{#if here && day}{' '}One day on {here.name} is {span(day)}.{/if}</p>

  <div class="flex flex-wrap items-center gap-2">
    <SelectField ariaLabel="Planet or moon" class="pointer-coarse:min-h-11" options={bodies.length ? bodies.map((b) => ({ id: b.id, label: `${b.name} (${b.system})` })) : [{ id: HOME_BODY, label: 'Nyx I' }]} value={body} onchange={(v) => (body = v)} />
    <SelectField ariaLabel="What to list" class="pointer-coarse:min-h-11" options={kinds.map((k) => ({ id: k.id, label: `${k.label} (${k.count})` }))} value={what} onchange={(v) => (what = v)} />
    <div class="relative min-w-48 flex-1 sm:max-w-sm">
      <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
      <Input type="search" bind:value={text} maxlength={2048} placeholder="Search, or paste a link or /showlocation" aria-label="Search this list, or paste a place link or a /showlocation line" class="h-8 pl-8 pointer-coarse:min-h-11" />
    </div>
  </div>

  <div bind:this={top}><Guidance bind:this={guide} /></div>

  {#if pasteError}<p class="text-destructive text-[12.5px]" role="alert">{pasteError}</p>{/if}
  {#if place || you}
    <div class="grid gap-3 md:grid-cols-2">
      {#if place}{@render card(place)}{/if}
      {#if you}{@render card(you)}{/if}
    </div>
    {#if way && place}<p class="text-[13px]" role="status">From there to {place.row.name}: <strong class="font-semibold">{metres(way.distance)}</strong> along the ground{way.bearing === null ? '' : `, ${bearingText(way.bearing)}`}.</p>{/if}
    {#if you}<p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.stale}</p>{/if}
  {/if}

  {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}

  {#if !view}
    {#if !error}<Skeleton class="h-72 w-full" />{/if}
  {:else}
    {#if !view.rows.length}<p class="text-[13px]" role="status">{TEXT.none}</p>{/if}
    {@render list(`In light: ${lists.light.length}`, 'most light left first', lists.light, true)}
    {@render list(`Dark: ${lists.dark.length}`, 'first to get light first', lists.dark, false)}
    {#if view.total > view.rows.length}<p class="text-muted-foreground text-[12.5px]" role="status">Showing {view.rows.length} of {view.total}. Search or pick a kind to see the others.</p>{/if}
    <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.worked} Places are from game build {view.build}.</p>
  {/if}
</div>
