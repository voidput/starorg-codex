<script lang="ts">
  /**
   * Screens and MFDs: which screen shows which cockpit, saved as a display set. The map numbers the
   * screens and each line says where its screen sits. A saved set changes only when the player picks
   * it here, and every change to it is listed first.
   */
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Input } from '@/components/ui/input';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import ScreenSelect from '@/components/telemetry/displays/ScreenSelect.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import type { ContractError } from '@/lib/contract/client';
  import { DISPLAY_MODES, monitorPixels, type DisplayMode, type MonitorInfo } from '@/lib/display';
  import { MAX_SETS, MAX_SET_NAME, MAX_SET_WINDOWS, refOf } from '@/lib/displaySets';
  import { shapeOf } from '@/lib/designer/shapes';
  import CockpitPreview from './CockpitPreview.svelte';
  import type { Draft } from './draft.svelte';
  import { screensChoice, setDiff, type Facts } from './features';
  import MonitorMap from './MonitorMap.svelte';
  import { mainOf, screenLabel, screenOrder } from './monitorMap';
  import { hiddenWindows, isMain, roomLeft, type ScreenLine } from './screens';
  import { screenSuggestions } from './suggest';

  let { draft, facts, canPlace, error, reading, onread, onphone }: { draft: Draft; facts: Facts; canPlace: boolean; error: ContractError | null; reading: boolean; onread: () => void; /** Use a phone or tablet in place of a second screen. */ onphone: () => void } = $props();

  const MODES: { id: DisplayMode; label: string }[] = [
    { id: 'fullscreen', label: 'Fullscreen' },
    { id: 'borderless', label: 'Borderless' },
    { id: 'windowed', label: 'Windowed' },
  ];
  const mons = $derived(facts.monitors);
  const order = $derived(screenOrder(mons));
  const main = $derived(mainOf(mons));
  const c = $derived(screensChoice(draft, facts));
  const suggested = $derived(screenSuggestions(mons, draft.activity ?? 'all'));
  const room = $derived(roomLeft(c.set, mons, c.lines));
  const hidden = $derived(hiddenWindows(c.set, mons));
  const diff = $derived(setDiff(c, facts));
  const targets = $derived([
    ...(facts.sets.length ? [{ id: 'keep', label: 'Keep my saved sets as they are' }] : []),
    ...(facts.sets.length < MAX_SETS ? [{ id: 'new', label: 'Save as a new set' }] : []),
    ...facts.sets.map((s) => ({ id: s.id, label: `Change ${s.name}` })),
  ]);
  const lineOf = (m: MonitorInfo): ScreenLine | undefined => {
    const r = refOf(m);
    return c.lines.find((l) => l.monitor.name === r.name && l.monitor.x === r.x && l.monitor.y === r.y);
  };
  function put(l: ScreenLine, patch: Partial<ScreenLine>) {
    draft.screens.lines = $state.snapshot(c.lines).map((x) => (x.monitor.x === l.monitor.x && x.monitor.y === l.monitor.y && x.monitor.name === l.monitor.name ? { ...x, ...patch } : x));
  }
  function pickTarget(id: string) {
    // Another set: its own lines and name, not the ones set for this one.
    draft.screens = { target: id, name: null, lines: null };
  }
</script>

{#if error}
  <ErrorState title="Could not read your screens" {error} onretry={onread} />
{:else if !mons.length}
  <p class="text-muted-foreground" role="status">{reading ? 'Reading your screens…' : 'No screen was found.'}</p>
{:else}
  {#if facts.setsLocked}
    <p class="text-warning">Your display sets were saved by a newer version of StarOrg Codex, so setup leaves them as they are.</p>
  {:else if facts.sets.length}
    <div class="flex max-w-3xl flex-wrap items-center gap-x-3 gap-y-1.5">
      <label for="set-target" class="font-medium">Display set</label>
      <SelectField id="set-target" ariaLabel="Display set" options={targets} value={c.target} onchange={pickTarget} class="min-w-48" />
    </div>
  {/if}

  {#if c.target === 'keep'}
    <p class="text-muted-foreground max-w-3xl">Your saved sets stay as they are. Which one opens with the game is asked under Starting up.</p>
  {:else}
    {#if mons.length === 1}
      <section class="border-warning/40 bg-warning/5 grid max-w-3xl justify-items-start gap-2 rounded-lg border p-3">
        <p>Only one screen is connected. A display would cover part of the game. Use a phone or tablet instead.</p>
        {#if facts.has.phone}<Button variant="outline" size="sm" onclick={onphone}><MonitorSmartphone aria-hidden="true" /> Use a phone or tablet</Button>{/if}
      </section>
    {:else}
      <div class="grid items-center gap-x-6 gap-y-3 md:grid-cols-[minmax(0,420px)_minmax(0,1fr)]">
        <MonitorMap monitors={mons} used={(m) => !!lineOf(m)?.use} />
        <div class="grid gap-2">
          <p class="text-muted-foreground">Which is which: the numbers match the map; each line says where the screen sits.</p>
          {#if !canPlace}<p class="text-muted-foreground">On this desktop a display can only be sent to a chosen screen in fullscreen.</p>{/if}
          <p class="text-muted-foreground">At most {MAX_SET_WINDOWS} displays on this PC.</p>
        </div>
      </div>
    {/if}

    <div class="grid gap-3 xl:grid-cols-2">
      {#each order as m, i (`${m.name}|${m.x}|${m.y}`)}
        {@const l = lineOf(m)}
        {#if l}
          {@const px = monitorPixels(m)}
          {@const s = suggested.find((x) => x.monitor === m)}
          {@const game = isMain(l, mons)}
          <fieldset class="bg-card/80 min-w-0 rounded-lg border p-3" data-screen={i + 1}>
            <legend class="sr-only">{screenLabel(mons, m)}</legend>
            <div class="flex flex-wrap items-start justify-between gap-3">
              <div class="grid min-w-0 flex-1 basis-56 content-start gap-2">
                <p class="font-semibold" aria-hidden="true">{screenLabel(mons, m)}</p>
                <span class="flex items-center gap-2">
                  <Checkbox id="use-screen-{i}" checked={l.use} disabled={!l.use && !room} onCheckedChange={(v) => put(l, { use: v === true })} />
                  <label for="use-screen-{i}" class="cursor-pointer">Use this screen</label>
                </span>
                {#if game && !l.use}<p class="text-muted-foreground text-[12.5px]">The game runs here. Leave it free.</p>
                {:else if game}<p class="text-warning text-[12.5px]">The game runs here: a display would cover it.</p>
                {:else if !l.use && !room}<p class="text-muted-foreground text-[12.5px]">At most {MAX_SET_WINDOWS} displays on this PC.</p>{/if}
                {#if l.use}
                  <div class="flex flex-wrap gap-2">
                    <ScreenSelect value={l.screen} name={l.screen_name} ariaLabel="Cockpit on screen {i + 1}" class="max-w-full" onchange={(id, name) => put(l, { screen: id, screen_name: name })} />
                    <SelectField options={MODES} value={l.mode} ariaLabel="How it opens on screen {i + 1}" onchange={(v) => put(l, { mode: v })} />
                  </div>
                  {#if !canPlace && l.mode !== 'fullscreen'}<p class="text-warning text-[12.5px]">In {l.mode} this desktop decides where it opens.</p>{/if}
                  {#if s}<p class="text-muted-foreground text-[12.5px]">Suggested: {facts.nameOf(s.screen) ?? 'Full dashboard'}, {s.why}.{#if s.screen !== l.screen}{' '}<Button variant="link" size="xs" class="h-auto p-0" onclick={() => put(l, { screen: s.screen, screen_name: facts.nameOf(s.screen) })}>Use it</Button>{/if}</p>{/if}
                {/if}
              </div>
              {#if l.use}<CockpitPreview id={l.screen} shape={shapeOf(px.w, px.h) ?? 'wide'} boxW={210} boxH={150} />{/if}
            </div>
          </fieldset>
        {/if}
      {/each}
    </div>

    <div class="grid max-w-3xl gap-2">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
        <label for="set-name" class="font-medium">Name of the set</label>
        <Input id="set-name" class="h-8 w-56" maxlength={MAX_SET_NAME} value={c.name} oninput={(e) => (draft.screens.name = e.currentTarget.value)} />
      </div>
      {#if hidden.length}<p class="text-muted-foreground text-[12.5px]">{hidden.length} more {hidden.length === 1 ? 'display' : 'displays'} in this set {hidden.length === 1 ? 'is' : 'are'} for a screen that is not connected now, or for any screen. {hidden.length === 1 ? 'It stays' : 'They stay'}.</p>{/if}
      {#if c.set}
        <div role="status" class="text-[12.5px]">
          {#if diff.length}<p class="font-medium">What changes in {c.set.name}:</p><ul class="text-muted-foreground list-disc pl-5">{#each diff as x (x)}<li>{x}</li>{/each}</ul>
          {:else}<p class="text-muted-foreground">Nothing changes in {c.set.name}.</p>{/if}
        </div>
      {/if}
    </div>
  {/if}
  {#if !main}<p class="text-muted-foreground">Your desktop does not say which screen is the main one.</p>{/if}
{/if}
