<script lang="ts">
  /**
   * One display set: its name and, for each display it opens, the screen, the monitor and the
   * mode, and for each paired phone or tablet its screen (lib/displaySets.ts). Fullscreen needs a monitor. A monitor that is not connected now
   * stays as chosen and is named so. What stops a device line is said under it; "Screens on this
   * device" is turned on here only by its own button.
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
  import { DISPLAY_MODES, DISPLAY_MODE_LABELS, monitorLabel, monitorName, type DisplayMode } from '@/lib/display';
  import { MAX_SET_DEVICES, MAX_SET_NAME, MAX_SET_WINDOWS, deviceName, deviceStop, devicesOf, findMonitor, newEntry, pairedDevice, refOf, screenOf, setProblem, windowsOf, type DeviceEntry, type DisplaySet, type SetEntry, type WindowEntry } from '@/lib/displaySets';
  import type { LanDevice } from '@/lib/contract/lan';
  import { displays } from '@/lib/stores/displays.svelte';
  import { lan } from '@/lib/stores/lan.svelte';

  let { set, mons, onclose }: { set: DisplaySet; mons: DisplayMonitors | null; onclose: () => void } = $props();

  const uid = $props.id();
  let draft = $state<DisplaySet>(untrack(() => $state.snapshot(set)));
  const isNew = $derived(!displays.sets.some((s) => s.id === set.id));
  const list = $derived(Array.isArray(mons?.monitors) ? mons.monitors : []);
  const problem = $derived(setProblem(draft, displays.sets));
  $effect(() => lan.watch());
  const windows = $derived(windowsOf(draft));
  const devices = $derived(devicesOf(draft));
  const paired = $derived(lan.available && Array.isArray(lan.status?.devices) ? lan.status.devices : []);
  const unused = $derived(paired.filter((d) => !devices.some((e) => e.device === d.id)));
  /** The ready-made screen for a phone, until another one is picked. */
  const FIRST = 'builtin-design-dashboard-phone';
  function addDevice(d: LanDevice | undefined) {
    if (!d) return;
    const screen = d.screen ?? FIRST;
    draft.entries.push({ kind: 'device', device: d.id, device_name: d.name, screen, screen_name: displays.nameOf(screen) });
  }
  function pickDevice(e: DeviceEntry, id: string) {
    const d = paired.find((x) => x.id === id);
    if (d) (e.device = d.id), (e.device_name = d.name);
  }
  const remove = (e: SetEntry) => (draft.entries = draft.entries.filter((x) => x !== e));
  let turnOnError = $state<string | null>(null);
  async function turnOn(e: DeviceEntry) {
    turnOnError = null;
    if (await lan.screens(e.device, true)) return;
    turnOnError = lan.error;
    lan.error = null;
  }
  let tried = $state(false);
  let failed = $state(false);

  const ANY = 'any';
  const KEPT = 'kept';
  function monitorValue(e: WindowEntry): string {
    if (!e.monitor) return ANY;
    const m = findMonitor(e.monitor, list);
    return m ? String(list.findIndex((x) => x === m)) : KEPT;
  }
  function pickMonitor(e: WindowEntry, v: string) {
    if (v === KEPT) return;
    const m = v === ANY ? null : list[Number(v)];
    e.monitor = m ? refOf(m) : null;
    if (!m && e.mode === 'fullscreen') e.mode = 'windowed';
  }
  function save(e: SubmitEvent) {
    e.preventDefault();
    tried = true;
    if (problem) return;
    // A line saved before 2.3 with no cockpit is stored with the one it opens.
    for (const e of windows) if (!e.screen) [e.screen, e.screen_name] = [screenOf(e).id, screenOf(e).name];
    failed = !displays.saveSet($state.snapshot(draft));
    if (!failed) onclose();
  }
  const SELECT = 'border-input bg-background focus-visible:ring-ring/60 h-8 w-full min-w-0 rounded-md border px-2 text-[13px] outline-none focus-visible:ring-2';
</script>

<Dialog.Root bind:open={() => true, (v) => { if (!v) onclose(); }}>
  <Dialog.Content class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-3xl">
    <Dialog.Header>
      <Dialog.Title>{isNew ? 'New display set' : `Edit ${set.name}`}</Dialog.Title>
      <Dialog.Description>Which cockpit opens on which monitor{#if lan.available}, phone or tablet{/if}.</Dialog.Description>
    </Dialog.Header>
    <form class="grid gap-3" onsubmit={save}>
      <div class="grid gap-1">
        <Label for="{uid}-name">Name</Label>
        <Input id="{uid}-name" bind:value={draft.name} maxlength={MAX_SET_NAME} autocomplete="off" placeholder="Flight desk" aria-invalid={tried && !!problem} aria-describedby={tried && problem ? `${uid}-problem` : undefined} />
      </div>
      {#each windows as e, i (i)}
        <fieldset class="grid gap-2 rounded-md border px-3 pt-1 pb-3">
          <legend class="px-1 text-[12.5px] font-medium">Display {i + 1}</legend>
          <div class="grid items-end gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1.9fr)_minmax(0,0.7fr)_auto]">
            <div class="grid gap-1 text-[12px]"><span class="text-muted-foreground">Cockpit</span>
              <ScreenSelect ariaLabel="Cockpit of display {i + 1}" class="w-full" value={screenOf(e).id} name={screenOf(e).name} onchange={(id, name) => ((e.screen = id), (e.screen_name = name))} />
            </div>
            <label class="grid gap-1 text-[12px]"><span class="text-muted-foreground">Monitor</span>
              <select class={SELECT} aria-label="Monitor of display {i + 1}" value={monitorValue(e)} onchange={(ev) => pickMonitor(e, ev.currentTarget.value)}>
                <option value={ANY}>Where the desktop puts it</option>
                {#each list as m, n (n)}<option value={String(n)}>{monitorLabel(m, n, list, mons?.can_place)}</option>{/each}
                {#if monitorValue(e) === KEPT}<option value={KEPT}>{e.monitor ? monitorName(e.monitor) : 'A monitor'} (not connected)</option>{/if}
              </select>
            </label>
            <label class="grid gap-1 text-[12px]"><span class="text-muted-foreground">Window</span>
              <select class={SELECT} aria-label="Window of display {i + 1}" value={e.mode} onchange={(ev) => (e.mode = ev.currentTarget.value as DisplayMode)}>
                {#each DISPLAY_MODES as m (m)}<option value={m} disabled={m === 'fullscreen' && !e.monitor}>{DISPLAY_MODE_LABELS[m]}</option>{/each}
              </select>
            </label>
            <Button size="icon-sm" variant="ghost" aria-label="Remove display {i + 1}" title="Remove" disabled={draft.entries.length < 2} onclick={() => remove(e)}><X aria-hidden="true" /></Button>
          </div>
        </fieldset>
      {/each}
      {#each devices as e, i (i)}
        {const stop = $derived(lan.status && deviceStop(e, lan.status, displays.screensNow))}
        {const there = $derived(!!pairedDevice(e, lan.status))}
        <fieldset class="grid gap-2 rounded-md border px-3 pt-1 pb-3" data-set-device>
          <legend class="px-1 text-[12.5px] font-medium">Phone or tablet {i + 1}</legend>
          <div class="grid items-end gap-2 sm:grid-cols-[minmax(0,1.2fr)_minmax(0,1.2fr)_minmax(0,0.8fr)_auto]">
            <div class="grid gap-1 text-[12px]"><span class="text-muted-foreground">Cockpit</span>
              <ScreenSelect device ariaLabel="Cockpit of phone or tablet {i + 1}" class="w-full" value={e.screen} name={e.screen_name} onchange={(id, name) => { if (id) (e.screen = id), (e.screen_name = name); }} />
            </div>
            <label class="grid gap-1 text-[12px] sm:col-span-2"><span class="text-muted-foreground">Device</span>
              <select class={SELECT} aria-label="Device of phone or tablet {i + 1}" value={e.device} onchange={(ev) => pickDevice(e, ev.currentTarget.value)}>
                {#if !there}<option value={e.device}>{deviceName(e, lan.status)}{lan.available ? ' (not paired)' : ''}</option>{/if}
                {#each paired.filter((d) => d.id === e.device || unused.includes(d)) as d (d.id)}<option value={d.id}>{d.name}</option>{/each}
              </select>
            </label>
            <Button size="icon-sm" variant="ghost" aria-label="Remove phone or tablet {i + 1}" title="Remove" disabled={draft.entries.length < 2} onclick={() => remove(e)}><X aria-hidden="true" /></Button>
          </div>
          {#if stop}
            <p class="flex flex-wrap items-center gap-2 text-[12px]" role="status">
              <span>{stop.text}</span>
              {#if stop.why === 'screens-off'}<Button size="xs" variant="outline" aria-label="Turn on screens on {deviceName(e, lan.status)}" onclick={() => void turnOn(e)}>Turn on</Button>{/if}
            </p>
          {/if}
        </fieldset>
      {/each}
      {#if turnOnError}<p class="text-destructive text-[12.5px]" role="alert">{turnOnError}</p>{/if}
      <div class="flex flex-wrap gap-2">
        {#if windows.length < MAX_SET_WINDOWS}
          <Button size="sm" variant="outline" onclick={() => draft.entries.push(newEntry())}><Plus aria-hidden="true" /> Add a display</Button>
        {/if}
        {#if unused.length && devices.length < MAX_SET_DEVICES}
          <Button size="sm" variant="outline" onclick={() => addDevice(unused[0])}><Plus aria-hidden="true" /> Add a phone or tablet</Button>
        {/if}
      </div>
      {#if windows.length}<p class="text-muted-foreground text-[12px]">
        Fullscreen needs a monitor.{#if mons && !mons.can_place}{' '}Your desktop places windows (Wayland), so only a fullscreen display goes to the monitor you pick. Drag the others there.{/if}
      </p>{/if}
      {#if devices.length}<p class="text-muted-foreground text-[12px]">A device that is away opens its screen when it comes back.</p>{/if}
      {#if tried && problem}<p id="{uid}-problem" class="text-destructive text-[12.5px]" role="alert">{problem}</p>{/if}
      {#if failed}<p class="text-destructive text-[12.5px]" role="alert">Not saved: this window cannot store settings.</p>{/if}
      <Dialog.Footer>
        <Button variant="outline" onclick={onclose}>Cancel</Button>
        <Button type="submit">Save</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
