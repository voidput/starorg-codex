<script lang="ts">
  /**
   * Cockpit > Display window (docs/plans/specs/cockpit-group.md,
   * docs/plans/specs/telemetry-display-window.md): the telemetry display window, a second window
   * for a touch panel or another screen.
   * - Open / Close it (lib/stores/displayWin.svelte.ts: the same state as the Live telemetry
   *   page's "Open telemetry display" button).
   * - Monitor: where it opens next time, from `telemetry_display_monitors` (centred there at its
   *   saved size), or where the desktop puts it; "Fullscreen when it opens" on that monitor. Not
   *   while it is open (it saves its own place as it moves: drag it there) and not under Wayland
   *   (`can_place` false: the desktop places windows).
   * - Window mode: DisplayModeSetting, the same component as Settings > Add-ons > Live telemetry
   *   (Windowed, Borderless, Fullscreen while open).
   * - What it shows: while it is open, the page it shows now (following included; the display
   *   says so under `DISPLAY_SHOWN_KEY`), else the page it opens on (Cockpit, Missions, Session,
   *   and Actions while shown; the same remembered page its own tabs set). A pick switches an
   *   open display at once, even to the saved page (`writePage`); "Actions page" (big buttons
   *   that press game actions; on by default for every display, new or used before, until
   *   turned off here: `actionsPageOn`); "Cockpit buttons" (the cockpit's lamps, gauges and
   *   pills press their game actions, in both PC windows; on by default: `cockpitButtonsOn`); and
   *   "Follow what I'm doing"
   *   (lib/follow.ts, off by default; the same switch as the display's bar).
   * Ownership: the monitor and the first page are set here only (Settings links here); the mode
   * is one setting shown in both places. All of it is the display's own saved state
   * (localStorage, displayWindow.ts), never a copy.
   */
  import { onMount } from 'svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import DisplayModeSetting from '@/components/settings/DisplayModeSetting.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { telemetryApi, type DisplayMonitors } from '@/lib/contract/telemetry';
  import { DISPLAY_ACTIONS_KEY, DISPLAY_COCKPIT_BUTTONS_KEY, DISPLAY_MODE_LABELS, DISPLAY_PAGE_KEY, DISPLAY_PAGE_LABELS, DISPLAY_SHOWN_KEY, actionsPageOn, cockpitButtonsOn, monitorLabel, monitorOf, pageShownOf, pagesFor, parseActionsPage, parseCockpitButtons, parsePage, type DisplayGeometry, type DisplayPage } from '@/lib/display';
  import { chooseMonitor, readSaved, savedPage, savePage, setOpenFullscreen, shownPage } from '@/lib/displayWindow';
  import { app } from '@/lib/stores/app.svelte';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { followSetting } from '@/lib/stores/follow.svelte';
  import { autoOpenSetting } from '@/lib/stores/displayAutoOpen.svelte';
  import { AUTO_TRIGGERS, AUTO_TRIGGER_LABELS, CHECK_EVERY_S, backgroundNote } from '@/lib/displayAutoOpen';
  import { relaySendsTo } from '@/lib/relay';
  import { relay } from '@/lib/stores/relay.svelte';
  import { lan } from '@/lib/stores/lan.svelte';

  const uid = $props.id();

  $effect(() => displayWin.watch());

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
  let saved = $state<DisplayGeometry | null>(readSaved());
  $effect(() => {
    if (!displayWin.open) saved = readSaved();
  });
  const list = $derived(Array.isArray(mons?.monitors) ? mons.monitors : []);
  const canPlace = $derived(!!mons?.can_place);
  const AUTO = 'auto';
  const options = $derived([{ id: AUTO, label: 'Where the desktop puts it' }, ...list.map((m, i) => ({ id: String(i), label: monitorLabel(m, i) }))]);
  const at = $derived(monitorOf(saved, list));
  const chosen = $derived(at === null ? AUTO : String(at));
  const monitorLocked = $derived(displayWin.open || !canPlace);
  let saveError = $state<string | null>(null);

  function pickMonitor(id: string) {
    const m = id === AUTO ? null : (list[Number(id)] ?? null);
    saveError = chooseMonitor(m) ? null : 'Not saved: this window cannot store settings.';
    saved = readSaved();
  }
  function pickFullscreen(on: boolean) {
    saveError = setOpenFullscreen(on) ? null : 'Not saved: this window cannot store settings.';
    saved = readSaved();
  }

  // ---- What it shows -------------------------------------------------------------------------
  // The two saved keys, read again on every `storage` event (the display's own tabs save the page;
  // it says what it shows now, following included): never a stale copy.
  let savedP = $state<DisplayPage>(savedPage());
  let shown = $state<DisplayPage | null>(shownPage());
  function readActions(): boolean {
    try {
      return actionsPageOn(localStorage);
    } catch {
      // Storage blocked: the default (on), as the display itself shows it.
      return true;
    }
  }
  let actionsOn = $state(readActions());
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
      if (e.key === DISPLAY_PAGE_KEY && e.newValue) savedP = parsePage(e.newValue);
      else if (e.key === DISPLAY_SHOWN_KEY) shown = e.newValue ? parsePage(e.newValue) : null;
      else if (e.key === DISPLAY_ACTIONS_KEY) actionsOn = parseActionsPage(e.newValue) ?? actionsOn;
      else if (e.key === DISPLAY_COCKPIT_BUTTONS_KEY) buttonsOn = parseCockpitButtons(e.newValue) ?? buttonsOn;
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  });
  /** While open, the page it shows now; closed, the page it opens on (the cockpit for a hidden Actions page). */
  const page = $derived(parsePage(pageShownOf(displayWin.open, shown, savedP), pagesFor(actionsOn)));
  const pageOptions = $derived(pagesFor(actionsOn).map((id) => ({ id, label: DISPLAY_PAGE_LABELS[id] })));
  let actionsError = $state<string | null>(null);
  function pickActions(on: boolean) {
    actionsOn = on;
    try {
      localStorage.setItem(DISPLAY_ACTIONS_KEY, on ? '1' : '0');
      actionsError = null;
    } catch {
      actionsError = 'Not saved: this window cannot store settings.';
    }
  }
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
  function pickPage(p: DisplayPage) {
    savedP = p;
    if (displayWin.open) shown = p;
    savePage(p);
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
  const notSaved = (ok: boolean) => (autoError = ok ? null : 'Not saved: this window cannot store settings.');
  // What the background read shares (relay, LAN view), as the Live telemetry settings say it.
  onMount(() => {
    if (!relay.status) void relay.load(true);
    lan.ensure();
  });

  const openSounds = () => ((app.settingsSection = 'telemetry-alerts'), app.go('settings'));
</script>

<div class="grid max-w-[1100px] gap-4">
  <Card.Root aria-labelledby="{uid}-win">
    <Card.Header>
      <Card.Title id="{uid}-win">Telemetry display window</Card.Title>
      <Card.Description>A second window with the cockpit, your missions and this session, made for a touch panel or another screen. It shows the same live data as the Live telemetry page.</Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-wrap items-center gap-3">
      <span role="status" class="flex items-center gap-2 text-[13px]">
        {#if displayWin.open}
          <ToneBadge tone="success" label="Open" />
          {#if displayWin.mode}<span class="text-muted-foreground">{DISPLAY_MODE_LABELS[displayWin.mode]}</span>{/if}
        {:else}
          <ToneBadge tone="muted" label="Closed" />
        {/if}
      </span>
      <Button size="sm" variant={displayWin.open ? 'outline' : 'default'} onclick={() => void displayWin.toggle()} disabled={displayWin.busy}>
        <MonitorUp aria-hidden="true" />
        {displayWin.open ? 'Close telemetry display' : 'Open telemetry display'}
      </Button>
    </Card.Content>
  </Card.Root>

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
              Your desktop places new windows here (Wayland): it opens where the desktop puts it. Drag it to the monitor you want; fullscreen covers that monitor.
            {:else if displayWin.open}
              It is open: drag it to another monitor and its place is remembered, or close it to choose here.
            {:else}
              Centred on that monitor at its last size. A monitor that is gone next time: the desktop places it.
            {/if}
          </span>
          {#if monError}<span class="text-destructive text-[12px]" role="alert">Monitors not read: {monError}</span>{/if}
          {#if saveError}<span class="text-destructive text-[12px]" role="alert">{saveError}</span>{/if}
        </div>
        <div class="flex items-center gap-1.5">
          <SelectField id="{uid}-mon" ariaLabel="Monitor the display window opens on" {options} value={chosen} disabled={monitorLocked || !mons} onchange={pickMonitor} />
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
            disabled={displayWin.open}
            onchange={pickFullscreen}
          />
        </div>
      {/if}
      <DisplayModeSetting label="Window mode" />
    </Card.Content>
  </Card.Root>

  <Card.Root aria-labelledby="{uid}-shows">
    <Card.Header>
      <Card.Title id="{uid}-shows">What it shows</Card.Title>
      <Card.Description>Pages you swipe or tap between: Cockpit (vitals, ship, shields), Missions (open contracts and cooldowns), Session (this session, the server, events) and, while it is on, Actions (big buttons that press game actions).</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2" id="display-page" data-setting-row>
        <div class="grid min-w-48 flex-1 gap-0.5">
          <span class="text-[12.5px] font-medium">Page it shows</span>
          <span class="text-muted-foreground text-[12px]">{displayWin.open ? 'The open window switches now.' : 'The page it opens on; its own tabs change it too.'}</span>
        </div>
        <Segmented ariaLabel="Page the display window shows" size="sm" options={pageOptions} value={page} onchange={pickPage} />
      </div>
      <div class="grid gap-1 rounded-md border px-3 py-2" id="display-actions" data-setting-row>
        <SwitchRow
          id="{uid}-actions"
          size="sm"
          label="Actions page"
          hint={'Big buttons that press game actions (lights, landing gear, shields…), grouped like the Actions tab on the Live telemetry page. They work while "Allow game actions" is on and the game runs; dangerous ones ask first, every time.'}
          checked={actionsOn}
          onchange={pickActions}
        />
        {#if actionsError}<span class="text-destructive text-[12px]" role="alert">{actionsError}</span>{/if}
      </div>
      <div class="grid gap-1 rounded-md border px-3 py-2" id="display-cockpit-buttons" data-setting-row>
        <SwitchRow
          id="{uid}-cockpit-buttons"
          size="sm"
          label="Cockpit buttons"
          hint={'The Cockpit\'s lamps, gauges and pills press their game action: tap to switch, hold where the game holds, and hold a dangerous one 1 second to arm it, then let go to send. Here and on the Live telemetry page; a paired phone follows its own "Allow actions". They work while "Allow game actions" is on and the game runs.'}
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
          hint="When what you do in game changes, the display window goes back to its Cockpit page and the Live telemetry page to Now. Off by default; the display's bar has the same switch."
          checked={followSetting.on}
          onchange={pickFollow}
        >
          {#snippet details()}
            <span class="text-muted-foreground text-[12px]">
              A change is going on foot, taking a seat in a ship or a ground vehicle, quantum travel, and the mining or salvage mode. The cockpit shows what fits each one by itself. A page switches only after the window has been left alone for 10 seconds, so it never moves while you use it; a page you pick yourself stays until the next change. The menu, loading screens and replays switch nothing.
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
          hint="Opens once per game, where and how it last opened, without taking the focus from the game (except when it opens fullscreen on Windows). Closed by hand, it waits for the next game start. With Live telemetry on."
          checked={autoOpenSetting.open}
          onchange={(on) => pickAuto('open', on)}
        />
        {#if autoOpenSetting.open}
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
          hint="Only a display that opened by itself, and only when the game program ends (not on a server disconnect)."
          checked={autoOpenSetting.close}
          disabled={!autoOpenSetting.open}
          onchange={(on) => pickAuto('close', on)}
        />
        {#if autoError}<span class="text-destructive text-[12px]" role="alert">{autoError}</span>{/if}
      </div>
      <p class="text-muted-foreground text-[12px]">
        Alerts show in this window; their sounds can play in the display window instead.
        <Button size="xs" variant="link" class="h-auto p-0 align-baseline text-[12px]" onclick={openSounds}>Alert sounds in Settings <ArrowRight aria-hidden="true" /></Button>
      </p>
    </Card.Content>
  </Card.Root>
</div>
