<script lang="ts">
  /**
   * The Live telemetry page's quick settings (docs/plans/specs/settings-tree.md): the few settings
   * people change while playing, so they need not leave the cockpit. Nothing here has state of
   * its own: every control reads and saves through the same stores and calls as Settings ->
   * Live telemetry (telemetryAlerts, bridge), with the same warnings and toasts.
   * - Notifications: Off / In app / In app + sound.
   * - With sound: Mute (the strip's Mute button's call), Critical alerts only, the master volume
   *   (shown while dragging, saved on release), the callout voice (one select; its Test is in
   *   Settings), and a link to every alert sound in Settings.
   * - LAN view (only in a build with it, `lan.available`): the switch, one status line, the
   *   paired devices, "Pair a device" (opens the page's pairing drawer, PairDrawer.svelte, which
   *   closes this one: one drawer at a time) and a link to the LAN view card in Settings.
   * - Stream overlay (only in a build with it, `overlay.available`): the switch, one status
   *   line, an overlay and "Copy browser source link" (its OBS URL, `overlay.copy`, as the card's
   *   Copy OBS URL) and a link to the overlay card in Settings.
   * - Game overlay: the switch, its status in one line and a link to its page.
   * - Telemetry display: Open / Close it (`displayWin`, the strip button's store), "Open the
   *   display when the game starts" (`autoOpenSetting`, as Cockpits > Display settings) and its
   *   window mode (DisplayModeSetting, the same component as Settings and Cockpits > Display
   *   settings); a link to Cockpits > Display settings for its monitor and cockpit.
   * - Bridge: serve telemetry to programs on this PC, and allow key presses from it, each with
   *   its warning; the dangerous actions are chosen in Settings.
   * The Live telemetry mode and channel are not here: they change USER.cfg and ask first, so they
   * stay in Settings ("All telemetry settings"). The LAN address and port, the overlay's port,
   * its overlays and privacy switches stay on their cards too.
   */
  import { untrack } from 'svelte';
  import { SYSTEM_VOICE, voiceGroups } from '@/lib/voicePacks';
  import PackVoiceOptions from '@/components/settings/sounds/PackVoiceOptions.svelte';
  import { effectiveVoiceIn } from '@/lib/soundPlan';
  import { soundIndex, voiceSelectValue } from '@/lib/packSounds';
  import { packs } from '@/lib/stores/packs.svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import DisplayModeSetting from '@/components/settings/DisplayModeSetting.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { TelemetryNotifications } from '@/lib/contract/telemetry';
  import { BRIDGE_WARNING, TRIGGERS_WARNING, bridgeView, triggersNote } from '@/lib/bridge';
  import { NOTIFICATION_MODES } from '@/lib/telemetryAlerts';
  import { lanStatusLine, pairedText } from '@/lib/lanView';
  import { overlayStatusLine } from '@/lib/overlayCard';
  import { app } from '@/lib/stores/app.svelte';
  import { bridge } from '@/lib/stores/bridge.svelte';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import { BRIDGE_PLUGIN } from '@/lib/plugins';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { autoOpenSetting } from '@/lib/stores/displayAutoOpen.svelte';
  import { displayName } from '@/lib/display';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import DisplayButton from '@/components/telemetry/displays/DisplayButton.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { overlay } from '@/lib/stores/overlay.svelte';
  import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
  import { gameOverlayLine } from '@/lib/gameOverlayCard';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';

  const uid = $props.id();

  $effect(() => {
    if (!telemetryAlerts.view) void telemetryAlerts.load();
  });
  $effect(() => untrack(() => bridge.watch()));
  // Counted watches: the page keeps LAN view and the display fresh too; this only adds a count.
  $effect(() => untrack(() => lan.watch()));
  $effect(() => untrack(() => overlay.watch()));
  $effect(() => untrack(() => displayWin.watch()));
  /** The display whose window mode is shown: the lowest open one, else the first. */
  const modeSlot = $derived(displayWin.openSlots[0] ?? 1);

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

  // LAN view: the shared store, as the card and the pairing drawer.
  const lst = $derived(lan.status);
  const lline = $derived(lst ? lanStatusLine(lst) : null);
  const setLan = (on: boolean) => lst && on !== lst.settings.enabled && void lan.configure({ ...lst.settings, enabled: on });
  /** The page's pairing drawer opens (the page closes this one), with a pairing window when LAN view listens. */
  function pairDevice() {
    telePanels.pairOpen = true;
    void lan.beginPairing();
  }

  // Stream overlay: the shared store, as the card.
  const ost = $derived(overlay.status);
  const oline = $derived(ost?.available ? overlayStatusLine(ost) : null);
  const views = $derived(Array.isArray(ost?.views) ? ost.views : []);
  let pickedView = $state('ship-bar');
  const view = $derived(views.find((v) => v.id === pickedView) ?? views[0] ?? null);
  const viewOptions = $derived(views.map((v) => ({ id: v.id, label: v.name })));
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => () => {
    if (copyTimer) clearTimeout(copyTimer);
  });
  async function copyLink() {
    if (!view || !(await overlay.copy(view.url))) return;
    copied = true;
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copied = false), 2000);
  }

  // Game overlay: the shared store, as its page. Without the design's name: the file is not read for it here.
  gameOverlay.ensure();
  const gst = $derived(gameOverlay.status);
  const gline = $derived(gst ? gameOverlayLine(gst, { design: null, monitor: null }) : null);

  // Telemetry display: "Open the display when the game starts" is saved in this window's storage.
  let autoError = $state<string | null>(null);
  const setAutoOpen = (on: boolean) => (autoError = autoOpenSetting.set('open', on) ? null : 'Not saved: this window cannot store settings.');
  function openDisplayPage() {
    telePanels.quickOpen = false;
    app.go('tele-display');
  }

  const LINK = 'text-primary focus-visible:ring-ring/60 inline-flex w-fit items-center gap-1 rounded-sm text-left text-[12px] outline-none hover:underline focus-visible:ring-2 pointer-coarse:min-h-11';
  const ROW = 'pointer-coarse:min-h-11 pointer-coarse:items-center';
  const BTN = 'w-fit pointer-coarse:min-h-11';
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
        <div class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 pointer-coarse:min-h-11">
          <label for="{uid}-voice" class="font-medium">Callout voice</label>
          <select
            id="{uid}-voice"
            class="border-input bg-background text-foreground focus-visible:ring-ring h-8 max-w-full min-w-0 rounded-md border px-2 text-[12px] focus-visible:ring-2 focus-visible:outline-none pointer-coarse:h-11"
            value={voiceSelectValue(sounds.voice, soundIndex(packs.status), effectiveVoiceIn(sounds.voice, soundIndex(packs.status)))}
            disabled={busy}
            onchange={(e) => {
              const v = e.currentTarget.value;
              void saveAlerts(() => telemetryAlerts.saveSounds({ ...sounds, voice: v }));
            }}
          >
            <option value={SYSTEM_VOICE}>This computer's voice</option>
            {#each voiceGroups() as g (g.category)}
              <optgroup label={g.label}>
                {#each g.packs as p (p.id)}<option value={p.id}>{p.name}{p.explicit ? ' (explicit language)' : ''}</option>{/each}
              </optgroup>
            {/each}
            <PackVoiceOptions shown={voiceSelectValue(sounds.voice, soundIndex(packs.status), effectiveVoiceIn(sounds.voice, soundIndex(packs.status)))} effective={effectiveVoiceIn(sounds.voice, soundIndex(packs.status))} />
          </select>
        </div>
        <button type="button" class={LINK} onclick={() => openSettings('tele-sounds-h')}>Alert sounds, per alert and per event <ArrowRight class="size-3" aria-hidden="true" /></button>
      {/if}
    {/if}
    {#if error}<p class="text-destructive [overflow-wrap:anywhere]" role="alert">{error}</p>{/if}
  </section>

  {#if lan.available && lst}
    <section class="grid gap-2.5 border-b py-3.5" aria-labelledby="{uid}-lan">
      <div class="grid gap-0.5">
        <h3 id="{uid}-lan" class="text-[13px] font-semibold">LAN view</h3>
        <p class="text-muted-foreground">Live telemetry on your own phone or tablet on this network.</p>
      </div>
      <SwitchRow
        id="{uid}-lan-on"
        size="sm"
        class={ROW}
        label="LAN view"
        hint="Only devices you pair here can see the data."
        checked={lst.settings.enabled}
        onchange={setLan}
      />
      {#if lline}
        <div class="flex flex-wrap items-center gap-2" role="status">
          <ToneBadge tone={lline.tone} label={lline.label} />
          <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">{lline.text}</span>
        </div>
      {/if}
      {#if lst.error}<p class="text-warning [overflow-wrap:anywhere]">{lst.error}</p>{/if}
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
        <Button size="sm" variant="outline" class={BTN} onclick={pairDevice}><Smartphone aria-hidden="true" /> Pair a device</Button>
        <span class="text-muted-foreground">{pairedText(lst.devices)}</span>
      </div>
      {#if lan.error && !telePanels.pairOpen}<p class="text-destructive [overflow-wrap:anywhere]" role="alert">{lan.error}</p>{/if}
      <button type="button" class={LINK} onclick={() => openSettings('lan-view')}>LAN view settings: address, port and devices <ArrowRight class="size-3" aria-hidden="true" /></button>
    </section>
  {/if}

  {#if ost?.available}
    <section class="grid gap-2.5 border-b py-3.5" aria-labelledby="{uid}-overlay">
      <div class="grid gap-0.5">
        <h3 id="{uid}-overlay" class="text-[13px] font-semibold">Stream overlay</h3>
        <p class="text-muted-foreground">Ship status and alerts as an OBS Browser Source, served only on this PC.</p>
      </div>
      <SwitchRow
        id="{uid}-overlay-on"
        size="sm"
        class={ROW}
        label="Stream overlay"
        hint="Anything it shows is visible to everyone watching your stream."
        checked={ost.enabled}
        onchange={(on) => on !== ost.enabled && void overlay.configure(on, ost.port)}
      />
      {#if oline}
        <div class="flex flex-wrap items-center gap-2" role="status">
          <ToneBadge tone={oline.tone} label={oline.label} />
          <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">{oline.text}</span>
        </div>
      {/if}
      {#if view}
        <div class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3">
          <label for="{uid}-overlay-view" class="font-medium">Overlay</label>
          <SelectField id="{uid}-overlay-view" ariaLabel="Overlay to copy" class="w-full min-w-0 pointer-coarse:min-h-11" options={viewOptions} value={view.id} onchange={(id) => (pickedView = id)} />
        </div>
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
          <Button size="sm" class={BTN} onclick={() => void copyLink()}>{copied ? 'Copied' : 'Copy browser source link'}</Button>
          <span class="text-muted-foreground">Size <span class="mono">{view.size}</span></span>
        </div>
        <span class="sr-only" role="status">{copied ? `${view.name} link copied` : ''}</span>
      {/if}
      {#if overlay.error}<p class="text-destructive [overflow-wrap:anywhere]" role="alert">{overlay.error}</p>{/if}
      <button type="button" class={LINK} onclick={() => ((telePanels.quickOpen = false), app.go('share-overlay'))}>Stream overlay: overlays, privacy and port <ArrowRight class="size-3" aria-hidden="true" /></button>
    </section>
  {/if}

  {#if gst && gline}
    <section class="grid gap-2.5 border-b py-3.5" aria-labelledby="{uid}-game-overlay">
      <div class="grid gap-0.5">
        <h3 id="{uid}-game-overlay" class="text-[13px] font-semibold">Game overlay</h3>
        <p class="text-muted-foreground">One of your overlays over the running game.</p>
      </div>
      <SwitchRow
        id="{uid}-game-overlay-on"
        size="sm"
        class={ROW}
        label="Show over the game"
        hint="See-through; every click and key goes on to the game."
        checked={gst.prefs.enabled}
        onchange={(on) => void gameOverlay.set({ enabled: on })}
      />
      {#if gst.prefs.enabled}
        <div class="flex flex-wrap items-center gap-2" role="status">
          <ToneBadge tone={gline.tone} label={gline.label} />
          <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">{gline.text}</span>
        </div>
      {/if}
      {#if gameOverlay.error && !gst.arrange}<p class="text-destructive [overflow-wrap:anywhere]" role="alert">{gameOverlay.error}</p>{/if}
      <button type="button" class={LINK} onclick={() => ((telePanels.quickOpen = false), app.go('game-overlay'))}>Game overlay: which one, monitor and size <ArrowRight class="size-3" aria-hidden="true" /></button>
    </section>
  {/if}

  <section class="grid gap-2.5 border-b py-3.5" aria-labelledby="{uid}-display">
    <div class="grid gap-0.5">
      <h3 id="{uid}-display" class="text-[13px] font-semibold">Cockpit display</h3>
      <p class="text-muted-foreground">A cockpit in a window of its own, for a touch panel or another screen.</p>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <DisplayButton class="pointer-coarse:min-h-11" />
      <span class="text-muted-foreground" role="status">{displayWin.openSlots.length > 1 ? `${displayWin.openSlots.length} open` : displayWin.open ? 'Open' : 'Closed'}</span>
    </div>
    <SwitchRow
      id="{uid}-display-auto"
      size="sm"
      class={ROW}
      label="Open it when the game starts"
      hint="Once per game, where and how it last opened, without taking the focus from the game."
      checked={autoOpenSetting.open}
      onchange={setAutoOpen}
    />
    {#if autoError}<p class="text-destructive" role="alert">{autoError}</p>{/if}
    {#key modeSlot}<DisplayModeSetting label={modeSlot === 1 ? 'Window mode' : `Window mode, ${displayName(modeSlot)}`} stack slot={modeSlot} />{/key}
    <button type="button" class={LINK} onclick={openDisplayPage}>Display settings: sets, monitors and more <ArrowRight class="size-3" aria-hidden="true" /></button>
  </section>

  {#if plugins.phase(BRIDGE_PLUGIN) === 'off'}
  <div class="border-b py-3.5"><PluginOff plugin={BRIDGE_PLUGIN} name="Telemetry bridge" text="For Stream Deck keys and dashboards on this PC." /></div>
  {:else if plugins.phase(BRIDGE_PLUGIN) !== 'loading'}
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
  {/if}

  <div class="py-3.5">
    <button type="button" class={LINK} onclick={() => openSettings('telemetry')}>All telemetry settings <ArrowRight class="size-3" aria-hidden="true" /></button>
  </div>
</div>
