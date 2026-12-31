<script lang="ts">
  /**
   * Cockpits > "Open now": each open display with the cockpit it shows (a picker changes it), its
   * mode and monitor, and Close; Close all; Save as a set; and the saved sets, one click each.
   * Making a set by hand, editing and deleting are in Display settings (DisplaySetsCard.svelte).
   * Its monitor comes from `telemetry_display_windows`, read again when a display opens, closes or
   * changes mode, and when this window gets the focus back.
   */
  import { onMount } from 'svelte';
  import Play from '@lucide/svelte/icons/play';
  import { Button } from '@/components/ui/button';
  import DisplaySetDialog from './DisplaySetDialog.svelte';
  import ThemePicker from '@/components/designer/ThemePicker.svelte';
  import ScreenSelect from './ScreenSelect.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { telemetryApi, type DisplayMonitors, type DisplayWindow } from '@/lib/contract/telemetry';
  import { DISPLAY_MODE_LABELS, displayName, monitorName, monitorPlaces, type DisplaySlot } from '@/lib/display';
  import { MAX_SETS, countText, entriesFromDevices, freshSetId, type DisplaySet } from '@/lib/displaySets';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { displays } from '@/lib/stores/displays.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  $effect(() => displayWin.watch());
  $effect(() => lan.watch());

  let windows = $state.raw<DisplayWindow[]>([]);
  let reads = 0;
  async function loadWindows() {
    const n = ++reads;
    try {
      const w = await telemetryApi.displayWindows();
      if (n === reads) windows = Array.isArray(w) ? w : [];
    } catch {
      /* the list shows what is open without its monitor */
    }
  }
  const openKey = $derived(displayWin.openSlots.map((s) => `${s}${displayWin.modeOf(s)}`).join());
  $effect(() => {
    void openKey;
    void loadWindows();
  });
  let mons = $state.raw<DisplayMonitors | null>(null);
  const loadMonitors = () => void telemetryApi.displayMonitors().then((m) => (mons = m), () => {});
  onMount(loadMonitors);
  function whereIs(s: DisplaySlot): string {
    const m = windows.find((w) => w.slot === s)?.monitor;
    if (!m) return '';
    const list = Array.isArray(mons?.monitors) ? mons.monitors : [];
    const i = list.findIndex((x) => x.name === m.name && x.x === m.x && x.y === m.y);
    const name = monitorName(m, i < 0 ? null : i);
    return list.length > 1 && i >= 0 ? `${name}, ${monitorPlaces(list, mons?.can_place)[i]}` : name;
  }

  let saving = $state.raw<DisplaySet | null>(null);
  const canSave = $derived(!displays.newer && (displayWin.open || entriesFromDevices(lan.status, () => null).length > 0));
  const full = $derived(displays.sets.length >= MAX_SETS);
  async function save() {
    try {
      const entries = await displays.openNow();
      if (entries.length) saving = { id: freshSetId(displays.sets), name: '', entries };
    } catch (e) {
      toast('error', 'Not read', toContractError(e).message);
    }
  }
  const nameNow = (s: DisplaySlot) => displays.nameOf(displays.shows[s] ?? '') ?? displays.screenName(s).replace(/^missing: /, '');
</script>

<svelte:window onfocus={() => (loadMonitors(), void loadWindows())} />

<section class="grid gap-2" aria-labelledby="cockpits-open">
  <div class="flex min-h-8 flex-wrap items-center gap-2">
    <h2 id="cockpits-open" class="text-[15px] font-semibold">Open now</h2>
    <p class="text-muted-foreground min-w-0 flex-1 text-[13px]" role="status">{displayWin.open ? '' : 'Nothing is open. Open one below: it gets a window of its own.'}</p>
    {#if canSave}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={full} title={full ? `At most ${MAX_SETS} sets` : undefined} onclick={() => void save()}>Save as a set</Button>{/if}
    {#if displayWin.open}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={displayWin.busy} onclick={() => void displays.close()}>Close all</Button>{/if}
  </div>
  {#if displayWin.open}
    <ul class="grid gap-1.5" aria-label="Open displays">
      {#each displayWin.openSlots as s (s)}
        {const mode = $derived(displayWin.modeOf(s))}
        <li class="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border px-3 py-1.5 text-[13px]">
          <span class="shrink-0 font-medium">{displayName(s)}</span>
          <ScreenSelect ariaLabel="Cockpit on display {s}" class="w-64 max-w-full pointer-coarse:h-11" value={displays.shows[s]} name={nameNow(s)} onchange={(id, name) => displays.pickScreen(s, id, name)} />
          {#if displays.shows[s]}<ThemePicker label="Theme on display {s}" own="Its own look" value={displays.themes[s]} onchange={(t) => displays.pickTheme(s, t)} />{/if}
          <span class="text-muted-foreground min-w-0 flex-1 truncate text-[12px]">{[mode && DISPLAY_MODE_LABELS[mode], whereIs(s)].filter(Boolean).join(', ')}</span>
          <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" aria-label="Close display {s}" disabled={displayWin.busy} onclick={() => void displays.close([s])}>Close</Button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if displays.sets.length}
    <ul class="flex flex-wrap items-center gap-2" aria-label="Saved sets">
      {#each displays.sets as s (s.id)}
        <li><Button size="sm" variant="outline" class="max-w-72 pointer-coarse:min-h-11" aria-label="Open {s.name}" title={countText(s)} disabled={displayWin.busy} onclick={() => void displays.openSet(s)}><Play aria-hidden="true" /> <span class="truncate">{s.name}</span></Button></li>
      {/each}
    </ul>
  {/if}
</section>

{#if saving}<DisplaySetDialog set={saving} {mons} onclose={() => (saving = null)} />{/if}
