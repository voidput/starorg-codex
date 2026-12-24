<script lang="ts">
  /**
   * One display set: its name and, for each display it opens, the screen, the monitor and the
   * mode (lib/displaySets.ts). Fullscreen needs a monitor. A monitor that is not connected now
   * stays as chosen and is named so.
   */
  import { untrack } from 'svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import ScreenSelect from './ScreenSelect.svelte';
  import type { DisplayMonitors } from '@/lib/contract/telemetry';
  import { DISPLAY_MODES, DISPLAY_MODE_LABELS, monitorLabel, type DisplayMode } from '@/lib/display';
  import { MAX_SET_NAME, MAX_SET_WINDOWS, findMonitor, newEntry, refOf, setProblem, type DisplaySet, type SetEntry } from '@/lib/displaySets';
  import { displays } from '@/lib/stores/displays.svelte';

  let { set, mons, onclose }: { set: DisplaySet; mons: DisplayMonitors | null; onclose: () => void } = $props();

  const uid = $props.id();
  let draft = $state<DisplaySet>(untrack(() => $state.snapshot(set)));
  const isNew = $derived(!displays.sets.some((s) => s.id === set.id));
  const list = $derived(Array.isArray(mons?.monitors) ? mons.monitors : []);
  const problem = $derived(setProblem(draft, displays.sets));
  let tried = $state(false);
  let failed = $state(false);

  const ANY = 'any';
  const KEPT = 'kept';
  function monitorValue(e: SetEntry): string {
    if (!e.monitor) return ANY;
    const m = findMonitor(e.monitor, list);
    return m ? String(list.indexOf(m)) : KEPT;
  }
  function pickMonitor(e: SetEntry, v: string) {
    if (v === KEPT) return;
    const m = v === ANY ? null : list[Number(v)];
    e.monitor = m ? refOf(m) : null;
    if (!m && e.mode === 'fullscreen') e.mode = 'windowed';
  }
  function save(e: SubmitEvent) {
    e.preventDefault();
    tried = true;
    if (problem) return;
    failed = !displays.saveSet($state.snapshot(draft));
    if (!failed) onclose();
  }
  const SELECT = 'border-input bg-background focus-visible:ring-ring/60 h-8 w-full min-w-0 rounded-md border px-2 text-[13px] outline-none focus-visible:ring-2';
</script>

<Dialog.Root bind:open={() => true, (v) => { if (!v) onclose(); }}>
  <Dialog.Content class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>{isNew ? 'New display set' : `Edit ${set.name}`}</Dialog.Title>
      <Dialog.Description>Which screen opens on which monitor.</Dialog.Description>
    </Dialog.Header>
    <form class="grid gap-3" onsubmit={save}>
      <div class="grid gap-1">
        <Label for="{uid}-name">Name</Label>
        <Input id="{uid}-name" bind:value={draft.name} maxlength={MAX_SET_NAME} autocomplete="off" placeholder="Flight desk" aria-invalid={tried && !!problem} aria-describedby={tried && problem ? `${uid}-problem` : undefined} />
      </div>
      {#each draft.entries as e, i (i)}
        <fieldset class="grid gap-2 rounded-md border px-3 pt-1 pb-3">
          <legend class="px-1 text-[12.5px] font-medium">Display {i + 1}</legend>
          <div class="grid items-end gap-2 sm:grid-cols-[minmax(0,1.2fr)_minmax(0,1.2fr)_minmax(0,0.8fr)_auto]">
            <div class="grid gap-1 text-[12px]"><span class="text-muted-foreground">Screen</span>
              <ScreenSelect ariaLabel="Screen of display {i + 1}" class="w-full" value={e.screen} name={e.screen_name} onchange={(id, name) => ((e.screen = id), (e.screen_name = name))} />
            </div>
            <label class="grid gap-1 text-[12px]"><span class="text-muted-foreground">Monitor</span>
              <select class={SELECT} aria-label="Monitor of display {i + 1}" value={monitorValue(e)} onchange={(ev) => pickMonitor(e, ev.currentTarget.value)}>
                <option value={ANY}>Where the desktop puts it</option>
                {#each list as m, n (n)}<option value={String(n)}>{monitorLabel(m, n)}</option>{/each}
                {#if monitorValue(e) === KEPT}<option value={KEPT}>{e.monitor?.name ?? 'A monitor'} (not connected)</option>{/if}
              </select>
            </label>
            <label class="grid gap-1 text-[12px]"><span class="text-muted-foreground">Window</span>
              <select class={SELECT} aria-label="Window of display {i + 1}" value={e.mode} onchange={(ev) => (e.mode = ev.currentTarget.value as DisplayMode)}>
                {#each DISPLAY_MODES as m (m)}<option value={m} disabled={m === 'fullscreen' && !e.monitor}>{DISPLAY_MODE_LABELS[m]}</option>{/each}
              </select>
            </label>
            <Button size="icon-sm" variant="ghost" aria-label="Remove display {i + 1}" title="Remove" disabled={draft.entries.length < 2} onclick={() => draft.entries.splice(i, 1)}><X aria-hidden="true" /></Button>
          </div>
        </fieldset>
      {/each}
      {#if draft.entries.length < MAX_SET_WINDOWS}
        <Button size="sm" variant="outline" class="w-fit" onclick={() => draft.entries.push(newEntry())}><Plus aria-hidden="true" /> Add a display</Button>
      {/if}
      <p class="text-muted-foreground text-[12px]">
        Fullscreen needs a monitor.{#if mons && !mons.can_place}{' '}Your desktop places windows (Wayland), so only a fullscreen display goes to the monitor you pick. Drag the others there.{/if}
      </p>
      {#if tried && problem}<p id="{uid}-problem" class="text-destructive text-[12.5px]" role="alert">{problem}</p>{/if}
      {#if failed}<p class="text-destructive text-[12.5px]" role="alert">Not saved: this window cannot store settings.</p>{/if}
      <Dialog.Footer>
        <Button variant="outline" onclick={onclose}>Cancel</Button>
        <Button type="submit">Save</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
