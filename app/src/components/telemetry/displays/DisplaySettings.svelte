<script lang="ts">
  /**
   * Cockpits > Display settings (docs/plans/specs/cockpit-group.md,
   * docs/plans/specs/telemetry-display-window.md): how the displays open and what they show. What
   * is open now is OpenNow.svelte.
   * - Display sets (DisplaySetsCard.svelte).
   * - The cards under them are one display's own; with "Display 1", "Display 2"... picked above them.
   * - Monitor: where it opens next time, from `telemetry_display_monitors` (centred there at its
   *   saved size), or where the desktop puts it; "Fullscreen when it opens" on that monitor. Not
   *   while it is open (it saves its own place as it moves: drag it there) and not under Wayland
   *   (`can_place` false: the desktop places windows).
   * - Window mode: DisplayModeSetting, the same component as Settings > Add-ons > Live telemetry
   *   (Windowed, Borderless, Fullscreen while open).
   * - What it shows: its cockpit and how it is used (touch, pointer, view only: `VIEW_INPUT_KEY`);
   *   "Place and destination" (this display's own switch, viewPlaces.svelte.ts); "Cockpit buttons"
   *   (the lamps, gauges and pills of the Live telemetry page's cockpit press their game actions;
   *   on by default: `cockpitButtonsOn`; the keys of a cockpit on a display are its own); and
   *   "Follow what I'm doing" (the Live telemetry page's, lib/follow.ts, off by default; the same
   *   switch as in Settings).
   * Ownership: the monitor and the cockpit are set here only (Settings links here); the mode
   * is one setting shown in both places. All of it is the display's own saved state
   * (localStorage, displayWindow.ts), never a copy.
   */
  import { onMount } from 'svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import DisplaySetsCard from '@/components/telemetry/displays/DisplaySetsCard.svelte';
  import HeaderSelect from '@/components/designer/HeaderSelect.svelte';
  import ScreenSelect from '@/components/telemetry/displays/ScreenSelect.svelte';
  import DisplayModeSetting from '@/components/settings/DisplayModeSetting.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { telemetryApi, type DisplayMonitors } from '@/lib/contract/telemetry';
  import { DISPLAY_COCKPIT_BUTTONS_KEY, DISPLAY_SLOTS, cockpitButtonsOn, displayName, monitorLabel, monitorOf, parseCockpitButtons, type DisplayGeometry, type DisplaySlot } from '@/lib/display';
  import { chooseMonitor, readSaved, setOpenFullscreen } from '@/lib/displayWindow';
  import { app } from '@/lib/stores/app.svelte';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { slotsShown } from '@/lib/displaySets';
  import { displays } from '@/lib/stores/displays.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { VIEW_INPUT_KEY, parseInputChoice, viewWin } from '@/lib/designer/viewer';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import { followSetting } from '@/lib/stores/follow.svelte';
  import { autoOpenSetting } from '@/lib/stores/displayAutoOpen.svelte';
  import { AUTO_TRIGGERS, AUTO_TRIGGER_LABELS, CHECK_EVERY_S, autoWhat, backgroundNote, type AutoWhatSaved } from '@/lib/displayAutoOpen';
  import { relaySendsTo } from '@/lib/relay';
  import { relay } from '@/lib/stores/relay.svelte';
  import { lan } from '@/lib/stores/lan.svelte';

  const uid = $props.id();

  $effect(() => displayWin.watch());
  designer.ensure();

  /** The display the cards below are about. */
  let slot = $state<DisplaySlot>(1);
  const isOpen = $derived(displayWin.isOpen(slot));
  const opensWith = $derived(displays.opensWith(slot));
  function pickSlot(s: DisplaySlot) {
    slot = s;
    saved = readSaved(s);
    input = readInput(s);
    saveError = null;
    placesError = null;
  }

  // ---- How it is used ------------------------------------------------------------------------
  function readInput(s: DisplaySlot): string {
    try {
      return parseInputChoice(localStorage.getItem(VIEW_INPUT_KEY(viewWin(s)))) ?? 'auto';
    } catch {
      return 'auto';
    }
  }
  let input = $state(readInput(1));
  function pickInput(v: string) {
    input = v;
    try {
      if (v === 'auto') localStorage.removeItem(VIEW_INPUT_KEY(viewWin(slot)));
      else localStorage.setItem(VIEW_INPUT_KEY(viewWin(slot)), v);
    } catch {
      /* storage blocked: the display stays on Automatic */
    }
  }

  // ---- Monitors ------------------------------------------------------------------------------
  let mons = $state<DisplayMonitors | null>(null);
  let monError = $state<string | null>(null);
  let loading = $state(false);
  async function loadMonitors() {
    loading = true;
    monError = null;
    try {
      mons = await telemetryApi.displayMonitors();
    } catch (e) {
      monError = toContractError(e).message;
    } finally {
      loading = false;
    }
  }
  onMount(() => void loadMonitors());

  /** The saved place, read again after each change here and when the display closes (it saves its own). */
  let saved = $state<DisplayGeometry | null>(readSaved(1));
  $effect(() => {
    if (!isOpen) saved = readSaved(slot);
  });
  const list = $derived(Array.isArray(mons?.monitors) ? mons.monitors : []);
  /** Three, more with more monitors, and every one that is or was in use. */
  const offered = $derived(slotsShown(list.length, DISPLAY_SLOTS.filter((s) => displayWin.isOpen(s) || readSaved(s) !== null || displays.shows[s] !== null)));
  const canPlace = $derived(!!mons?.can_place);
  const AUTO = 'auto';
  const options = $derived([{ id: AUTO, label: 'Where the desktop puts it' }, ...list.map((m, i) => ({ id: String(i), label: monitorLabel(m, i, list, canPlace) }))]);
  const at = $derived(monitorOf(saved, list));
  const chosen = $derived(at === null ? AUTO : String(at));
  const monitorLocked = $derived(isOpen || !canPlace);
  let saveError = $state<string | null>(null);

  function pickMonitor(id: string) {
    const m = id === AUTO ? null : (list[Number(id)] ?? null);
    saveError = chooseMonitor(slot, m) ? null : 'Not saved: this window cannot store settings.';
    saved = readSaved(slot);
  }
  function pickFullscreen(on: boolean) {
    saveError = setOpenFullscreen(slot, on) ? null : 'Not saved: this window cannot store settings.';
    saved = readSaved(slot);
  }

  // ---- What it shows -------------------------------------------------------------------------
  function readButtons(): boolean {
    try {
      return cockpitButtonsOn(localStorage);
    } catch {
      // Storage blocked: the default (on), as both windows show it.
      return true;
    }
  }
  let buttonsOn = $state(readButtons());
  onMount(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === DISPLAY_COCKPIT_BUTTONS_KEY) buttonsOn = parseCockpitButtons(e.newValue) ?? buttonsOn;
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  });
  let buttonsError = $state<string | null>(null);
  function pickButtons(on: boolean) {
    buttonsOn = on;
    try {
      localStorage.setItem(DISPLAY_COCKPIT_BUTTONS_KEY, on ? '1' : '0');
      buttonsError = null;
    } catch {
      buttonsError = 'Not saved: this window cannot store settings.';
    }
  }
  // Place, destination and climb height on this display's cockpit: its own switch, on by default.
  const places = $derived(viewPlaces(viewWin(slot)));
  let placesError = $state<string | null>(null);
  function pickPlaces(on: boolean) {
    placesError = places.set(on) ? null : 'Not saved: this window cannot store settings.';
  }

  let followError = $state<string | null>(null);
  function pickFollow(on: boolean) {
    followError = followSetting.set(on) ? null : 'Not saved: this window cannot store settings.';
  }
  let autoError = $state<string | null>(null);
  function pickAuto(which: 'open' | 'close', on: boolean) {
    autoError = autoOpenSetting.set(which, on) ? null : 'Not saved: this window cannot store settings.';
  }
  const triggerOptions = AUTO_TRIGGERS.map((id) => ({ id, label: AUTO_TRIGGER_LABELS[id] }));
  const everyOptions = CHECK_EVERY_S.map((s) => ({ id: s, label: `${s} s` }));
  const which = $derived(autoWhat(autoOpenSetting.what, displays.sets));
  const whichOptions = $derived<{ id: AutoWhatSaved; label: string }[]>([
    { id: 'last', label: 'What I opened last' },
    ...displays.sets.map((s) => ({ id: `set:${s.id}` as const, label: s.name })),
    ...(which.kind === 'gone' ? [{ id: autoOpenSetting.what, label: 'A set that is gone' }] : []),
  ]);
  const notSaved = (ok: boolean) => (autoError = ok ? null : 'Not saved: this window cannot store settings.');
  // What the background read shares (relay, LAN view), as the Live telemetry settings say it.
  onMount(() => {
    if (!relay.status) void relay.load(true);
    lan.ensure();
  });

  const openSounds = () => ((app.settingsSection = 'telemetry-alerts'), app.go('settings'));
</script>

<div class="grid max-w-[1100px] gap-4">
  <DisplaySetsCard {mons} />

  <div class="flex flex-wrap items-center gap-3">
    <span class="text-[13px] font-medium">Settings of{offered.length > 4 ? ' display' : ''}</span>
    <Segmented ariaLabel="Display these settings are for" size="sm" options={offered.map((s) => ({ id: s, label: offered.length > 4 ? String(s) : displayName(s) }))} value={slot} onchange={pickSlot} />
  </div>

  <Card.Root aria-labelledby="{uid}-where">
    <Card.Header>
      <Card.Title id="{uid}-where">Where and how it opens</Card.Title>
      <Card.Description>The monitor and fullscreen are used the next time it opens; the mode applies at once while it is open.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2" id="display-monitor" data-setting-row>
        <div class="grid min-w-48 flex-1 gap-0.5">
          <span id="{uid}-mon-label" class="text-[12.5px] font-medium">Monitor</span>
          <span class="text-muted-foreground text-[12px]" id="{uid}-mon-hint">
            {#if mons && !canPlace}
              Your desktop places new windows here (Wayland): it opens where the desktop puts it. Drag it to the monitor you want; fullscreen covers that monitor. A display set can open it fullscreen on a monitor you pick.
            {:else if isOpen}
              It is open: drag it to another monitor and its place is remembered, or close it to choose here.
            {:else}
              Centred on that monitor at its last size. A monitor that is gone next time: the desktop places it.
            {/if}
          </span>
          {#if monError}<span class="text-destructive text-[12px]" role="alert">Monitors not read: {monError}</span>{/if}
          {#if saveError}<span class="text-destructive text-[12px]" role="alert">{saveError}</span>{/if}
        </div>
        <div class="flex items-center gap-1.5">
          <SelectField id="{uid}-mon" ariaLabel="Monitor the display opens on" {options} value={chosen} disabled={monitorLocked || !mons} onchange={pickMonitor} />
          <Button size="icon-sm" variant="ghost" aria-label="Read the monitors again" title="Read the monitors again" disabled={loading} onclick={() => void loadMonitors()}><RotateCw aria-hidden="true" /></Button>
        </div>
      </div>
      {#if canPlace && at !== null}
        <div class="rounded-md border px-3 py-2">
          <SwitchRow
            id="{uid}-fs"
            size="sm"
            label="Fullscreen when it opens"
            hint="Covers that monitor. Esc or F11 in the window leaves fullscreen."
            checked={!!saved?.fullscreen}
            disabled={isOpen}
            onchange={pickFullscreen}
          />
        </div>
      {/if}
      {#key slot}<DisplayModeSetting label="Window mode" {slot} />{/key}
    </Card.Content>
  </Card.Root>

  <Card.Root aria-labelledby="{uid}-shows">
    <Card.Header>
      <Card.Title id="{uid}-shows">What it shows</Card.Title>
      <Card.Description>The cockpit this display shows and how it is used.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2" id="display-screen" data-setting-row>
        <div class="grid min-w-48 flex-1 gap-0.5">
          <span class="text-[12.5px] font-medium">Cockpit</span>
          <span class="text-muted-foreground text-[12px]">What this display shows.</span>
        </div>
        <ScreenSelect ariaLabel="Cockpit of display {slot}" class="w-64 max-w-full" value={opensWith} name={displays.nameOf(opensWith) ?? displays.screenName(slot).replace(/^missing: /, '')} onchange={(id, name) => displays.pickScreen(slot, id, name)} />
      </div>
      <div class="grid gap-2 rounded-md border px-3 py-2" id="display-header" data-setting-row>
        <div class="grid gap-0.5">
          <span class="text-[12.5px] font-medium">Header row</span>
          <span class="text-muted-foreground text-[12px]">The same on every page of every cockpit. App switches are small icons beside the page tabs; a panel with anything else is a row under them. A paired device shows it too, but app switches are set on the PC. Any panel one row high can be one.</span>
        </div>
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
          <label class="min-w-48 flex-1 text-[12.5px]" for="{uid}-header-all">On all displays</label>
          <HeaderSelect id="{uid}-header-all" class="w-64 max-w-full" />
        </div>
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
          <label class="min-w-48 flex-1 text-[12.5px]" for="{uid}-header-own">On display {slot}</label>
          {#key slot}<HeaderSelect id="{uid}-header-own" win={viewWin(slot)} class="w-64 max-w-full" />{/key}
        </div>
      </div>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2" id="display-input" data-setting-row>
        <div class="grid min-w-48 flex-1 gap-0.5">
          <span class="text-[12.5px] font-medium">This display is</span>
          <span class="text-muted-foreground text-[12px]">Touch makes a cockpit's buttons larger; view only shows them and presses nothing.</span>
        </div>
        <Segmented ariaLabel="Input of display {slot}" size="sm" value={input} onchange={pickInput} options={[{ id: 'auto', label: 'Automatic' }, { id: 'touch', label: 'Touch' }, { id: 'pointer', label: 'Pointer' }, { id: 'view', label: 'View only' }]} />
      </div>
      <div class="grid gap-1 rounded-md border px-3 py-2" id="display-places" data-setting-row>
        <SwitchRow id="{uid}-places" size="sm" label="Place and destination" hint="Only on this PC's own windows. Never on a stream, a phone or the relay." checked={places.on} onchange={pickPlaces} />
        {#if placesError}<span class="text-destructive text-[12px]" role="alert">{placesError}</span>{/if}
      </div>
      <div class="grid gap-1 rounded-md border px-3 py-2" id="display-cockpit-buttons" data-setting-row>
        <SwitchRow
          id="{uid}-cockpit-buttons"
          size="sm"
          label="Cockpit buttons"
          hint={'On the Live telemetry page, the cockpit\'s lamps, gauges and pills press their game action: tap to switch, hold where the game holds, and hold a dangerous one 1 second to arm it, then let go to send. The keys of a cockpit on a display are its own, and a paired phone follows its own "Allow actions". They work while "Allow game actions" is on and the game runs.'}
          checked={buttonsOn}
          onchange={pickButtons}
        />
        {#if buttonsError}<span class="text-destructive text-[12px]" role="alert">{buttonsError}</span>{/if}
      </div>
      <div class="grid gap-1 rounded-md border px-3 py-2" id="display-follow" data-setting-row>
        <SwitchRow
          id="{uid}-follow"
          size="sm"
          label="Follow what I'm doing"
          hint="When what you do in game changes, the Live telemetry page goes back to Now. Off by default. A cockpit on a display turns its pages by its own rules."
          checked={followSetting.on}
          onchange={pickFollow}
        >
          {#snippet details()}
            <span class="text-muted-foreground text-[12px]">
              A change is going on foot, taking a seat in a ship or a ground vehicle, quantum travel, and the mining or salvage mode. A cockpit on a display turns its pages by its own rules, whatever this says. The page switches only after the window has been left alone for 10 seconds, so it never moves while you use it; a page you pick yourself stays until the next change. The menu, loading screens and replays switch nothing.
            </span>
          {/snippet}
        </SwitchRow>
        {#if followError}<span class="text-destructive text-[12px]" role="alert">{followError}</span>{/if}
      </div>
      <div class="grid gap-2 rounded-md border px-3 py-2" id="display-auto-open" data-setting-row>
        <SwitchRow
          id="{uid}-auto-open"
          size="sm"
          label="Open the display when the game starts"
          hint="Opens what you choose under Which, once per game, where and how it was, without taking the focus from the game (except when it opens fullscreen on Windows). Closed by hand, it waits for the next game start. With Live telemetry on."
          checked={autoOpenSetting.open}
          onchange={(on) => pickAuto('open', on)}
        />
        {#if autoOpenSetting.open}
          <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5" id="display-auto-what">
            <div class="grid min-w-48 flex-1 gap-0.5">
              <span class="text-[12.5px] font-medium">Which</span>
              <span class="text-[12px] {which.kind === 'gone' ? 'text-warning' : 'text-muted-foreground'}" role={which.kind === 'gone' ? 'status' : undefined}>
                {which.kind === 'gone' ? 'The set it opened is gone: it opens what you opened last.' : which.kind === 'set' ? 'This display set, each display on its own monitor.' : 'A display or a set, where and how it was.'}
              </span>
            </div>
            <SelectField ariaLabel="Which displays open with the game" options={whichOptions} value={autoOpenSetting.what} onchange={(w) => notSaved(autoOpenSetting.setWhat(w))} />
          </div>
          <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
            <div class="grid min-w-48 flex-1 gap-0.5">
              <span class="text-[12.5px] font-medium">Open it</span>
              <span class="text-muted-foreground text-[12px]">
                {autoOpenSetting.trigger === 'server'
                  ? `Once you are in the world on a server, not at the menu. ${backgroundNote(relaySendsTo(relay.status), lan.sharing)}`
                  : 'When the game program starts, before the menu.'}
              </span>
            </div>
            <Segmented ariaLabel="When the display opens" size="sm" options={triggerOptions} value={autoOpenSetting.trigger} onchange={(t) => notSaved(autoOpenSetting.setTrigger(t))} />
          </div>
          <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
            <div class="grid min-w-48 flex-1 gap-0.5">
              <span class="text-[12.5px] font-medium">Check for the game every</span>
              <span class="text-muted-foreground text-[12px]">Shorter notices the game sooner after it starts.</span>
            </div>
            <Segmented ariaLabel="How often to check for the game" size="sm" options={everyOptions} value={autoOpenSetting.every} onchange={(s) => notSaved(autoOpenSetting.setEvery(s))} />
          </div>
        {/if}
        <SwitchRow
          id="{uid}-auto-close"
          size="sm"
          label="Close it when the game closes"
          hint="Only displays that opened by themselves, and only when the game program ends (not on a server disconnect)."
          checked={autoOpenSetting.close}
          disabled={!autoOpenSetting.open}
          onchange={(on) => pickAuto('close', on)}
        />
        {#if autoError}<span class="text-destructive text-[12px]" role="alert">{autoError}</span>{/if}
      </div>
      <p class="text-muted-foreground text-[12px]">
        Alerts show in this window; their sounds can play in a display instead.
        <Button size="xs" variant="link" class="h-auto p-0 align-baseline text-[12px]" onclick={openSounds}>Alert sounds in Settings <ArrowRight aria-hidden="true" /></Button>
      </p>
    </Card.Content>
  </Card.Root>
</div>
