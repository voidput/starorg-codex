<script lang="ts">
  /**
   * The Live telemetry page's quick settings (docs/plans/specs/settings-tree.md): the few settings
   * people change while playing, so they need not leave the cockpit. Nothing here has state of
   * its own: every control reads and saves through the same stores and calls as Settings ->
   * Live telemetry (telemetryAlerts, bridge), with the same warnings and toasts.
   * - Notifications: Off / In app / In app + sound.
   * - With sound: Mute (the strip's Mute button's call), Critical alerts only, the master volume
   *   (shown while dragging, saved on release), and a link to every alert sound in Settings.
   * - Bridge: serve telemetry to programs on this PC, and allow key presses from it, each with
   *   its warning; the dangerous actions are chosen in Settings.
   * The Live telemetry mode and channel are not here: they change USER.cfg and ask first, so they
   * stay in Settings ("All telemetry settings").
   */
  import { untrack } from 'svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Skeleton } from '@/components/ui/skeleton';
  import Segmented from '@/components/common/Segmented.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { TelemetryNotifications } from '@/lib/contract/telemetry';
  import { BRIDGE_WARNING, TRIGGERS_WARNING, bridgeView, triggersNote } from '@/lib/bridge';
  import { NOTIFICATION_MODES } from '@/lib/telemetryAlerts';
  import { app } from '@/lib/stores/app.svelte';
  import { bridge } from '@/lib/stores/bridge.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';

  const uid = $props.id();

  $effect(() => {
    if (!telemetryAlerts.view) void telemetryAlerts.load();
  });
  $effect(() => untrack(() => bridge.watch()));

  const s = $derived(telemetryAlerts.settings);
  const sounds = $derived(s?.sounds ?? null);
  const busy = $derived(telemetryAlerts.busy);
  let error = $state<string | null>(null);

  async function saveAlerts(f: () => Promise<unknown>) {
    error = null;
    try {
      await f();
    } catch (e) {
      error = toContractError(e).message;
    }
  }

  const setMode = (m: TelemetryNotifications) => s && m !== s.notifications && void saveAlerts(() => telemetryAlerts.save({ ...s, notifications: m }));

  // The volume slider: shown while dragging, saved on release (as in Settings).
  let draft = $state<number | null>(null);
  const volume = $derived(draft ?? sounds?.volume ?? 0);

  const bst = $derived(bridge.st);
  const bview = $derived(bst ? bridgeView(bst) : null);
  const keysNote = $derived(bst ? triggersNote(bst) : null);

  /** Settings at a section; the drawer closes (the page is left). */
  function openSettings(section: string) {
    telePanels.quickOpen = false;
    app.settingsSection = section;
    app.go('settings');
  }

  const LINK = 'text-primary focus-visible:ring-ring/60 inline-flex w-fit items-center gap-1 rounded-sm text-left text-[12px] outline-none hover:underline focus-visible:ring-2 pointer-coarse:min-h-11';
  const ROW = 'pointer-coarse:min-h-11 pointer-coarse:items-center';
</script>

<div class="min-h-0 flex-1 overflow-y-auto px-4 text-[12px]" data-quick-settings>
  <section class="grid gap-2.5 border-y py-3.5" aria-labelledby="{uid}-alerts">
    <div class="grid gap-0.5">
      <h3 id="{uid}-alerts" class="text-[13px] font-semibold">Notifications</h3>
      <p class="text-muted-foreground">Low fuel, shields, hull and other alerts while this page is open.</p>
    </div>
    {#if !s || !sounds}
      <Skeleton class="h-8 w-full" />
    {:else}
      <Segmented ariaLabel="Live telemetry notifications" size="sm" options={NOTIFICATION_MODES} value={s.notifications} disabled={busy} onchange={setMode} />
      {#if s.notifications === 'in_app_sound'}
        <div class="grid gap-1">
          <SwitchRow id="{uid}-mute" size="sm" class={ROW} label="Mute" hint="No sound at all. Toasts and the Alerts panel still show." checked={sounds.muted} disabled={busy} onchange={() => void telemetryAlerts.toggleMute()} />
          <SwitchRow
            id="{uid}-critical"
            size="sm"
            class={ROW}
            label="Critical alerts only"
            hint="Info and warning alerts, and Game.log events, stay silent."
            checked={sounds.critical_only}
            disabled={busy}
            onchange={(on) => void saveAlerts(() => telemetryAlerts.saveSounds({ ...sounds, critical_only: on }))}
          />
        </div>
        <div class="grid grid-cols-[auto_minmax(0,1fr)_3rem] items-center gap-x-3 pointer-coarse:min-h-11">
          <label for="{uid}-volume" class="font-medium">Volume</label>
          <input
            id="{uid}-volume"
            type="range"
            class="accent-primary h-2 min-w-0 cursor-pointer pointer-coarse:h-11"
            min="0"
            max="100"
            step="5"
            value={volume}
            disabled={busy}
            aria-valuetext="{volume} percent"
            oninput={(e) => (draft = Number(e.currentTarget.value))}
            onchange={(e) => {
              const v = Number(e.currentTarget.value);
              draft = null;
              void saveAlerts(() => telemetryAlerts.saveSounds({ ...sounds, volume: v }));
            }}
          />
          <span class="mono text-right" aria-hidden="true">{volume}%</span>
        </div>
        <button type="button" class={LINK} onclick={() => openSettings('tele-sounds-h')}>Alert sounds, per alert and per event <ArrowRight class="size-3" aria-hidden="true" /></button>
      {/if}
    {/if}
    {#if error}<p class="text-destructive [overflow-wrap:anywhere]" role="alert">{error}</p>{/if}
  </section>

  <section class="grid gap-2.5 border-b py-3.5" aria-labelledby="{uid}-bridge">
    <div class="grid gap-0.5">
      <h3 id="{uid}-bridge" class="text-[13px] font-semibold">Telemetry bridge</h3>
      <p class="text-muted-foreground">For Stream Deck keys and dashboards on this PC.</p>
    </div>
    {#if !bst}
      <Skeleton class="h-12 w-full" />
    {:else}
      <SwitchRow
        id="{uid}-bridge-on"
        size="sm"
        class={ROW}
        label="Serve telemetry to programs on this PC"
        hint="Programs on other computers cannot reach it."
        checked={bst.settings.enabled}
        disabled={bridge.busy}
        onchange={(on) => void bridge.save(on, bst.settings.port)}
      />
      <p class="text-warning flex items-start gap-1.5" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {BRIDGE_WARNING}</p>
      {#if bview}
        <div class="flex flex-wrap items-center gap-2" role="status">
          <ToneBadge tone={bview.tone} label={bview.label} />
          <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">{bview.sentence}</span>
        </div>
      {/if}
      <SwitchRow
        id="{uid}-bridge-keys"
        size="sm"
        class={ROW}
        label="Allow key presses from the bridge"
        hint="Lets those programs press the game keys this page offers."
        checked={bst.triggers.allow_triggers}
        disabled={bridge.busy}
        onchange={(on) => void bridge.saveKeys(on, bst.triggers.approved)}
      />
      <p class="text-warning flex items-start gap-1.5" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {TRIGGERS_WARNING}</p>
      {#if keysNote}<p class="text-muted-foreground">{keysNote}</p>{/if}
      {#if bst.triggers.allow_triggers}
        <button type="button" class={LINK} onclick={() => openSettings('bridge-keys')}>Choose dangerous actions in Settings <ArrowRight class="size-3" aria-hidden="true" /></button>
      {/if}
      {#if bridge.error}<p class="text-destructive [overflow-wrap:anywhere]" role="alert">{bridge.error}</p>{/if}
    {/if}
  </section>

  <div class="py-3.5">
    <button type="button" class={LINK} onclick={() => openSettings('telemetry')}>All telemetry settings <ArrowRight class="size-3" aria-hidden="true" /></button>
  </div>
</div>
