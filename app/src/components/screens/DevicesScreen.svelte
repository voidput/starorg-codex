<script lang="ts">
  /**
   * Devices (docs/plans/specs/v2-devices-and-bindings.md, section 12; experimental): hardware
   * lights that follow the game. The list on the left, the open device on the right
   * (DevicePanel: its lights, bindings, Test, rules and options). The screen follows the app's
   * channel ("Lights for LIVE"). Everything is off unless Devices is turned on in Settings →
   * Plugins (Virpil LEDs); a build without device support says so. Virpil devices are listed,
   * but their lights do nothing yet: the driver sends nothing until support is measured in.
   *
   * The list is read every 2 s while the screen is open (that is also what keeps the app
   * looking for devices), and again on the window's `devices` event.
   */
  import { onMount, untrack } from 'svelte';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import DeviceList from '@/components/devices/DeviceList.svelte';
  import DevicePanel from '@/components/devices/DevicePanel.svelte';
  import CopyLights from '@/components/devices/CopyLights.svelte';
  import { devicesApi, DEVICES_EVENT, type DevicesStatus, type SignalInfo } from '@/lib/contract/devices';
  import { inTauri, toContractError } from '@/lib/contract/client';
  import { channelLine, FIRST_CONNECT, providerText, screenState, TEXT } from '@/lib/devices';
  import { app } from '@/lib/stores/app.svelte';

  /** How often the list is read while the screen is open. */
  const POLL_MS = 2000;

  let status = $state<DevicesStatus | null>(null);
  let signals = $state<SignalInfo[]>([]);
  let error = $state<string | null>(null);
  let selected = $state<string | null>(null);
  /** Goes up on every list read that changed something, so the open device reads again. */
  let rev = $state(0);
  let noteSeen = $state(true);

  const target = $derived(app.target);
  const targetKey = $derived(app.targetKey);
  const view = $derived(screenState(status));
  const devices = $derived(Array.isArray(status?.devices) ? status.devices : []);
  const hasVirpil = $derived(devices.some((d) => d.support?.plugin === 'tools.starorg.virpil'));

  let seq = 0;
  let last = '';
  async function load() {
    const t = target;
    if (!t) return;
    const mine = ++seq;
    try {
      const s = await devicesApi.list(t);
      if (mine !== seq) return;
      const text = JSON.stringify(s);
      if (text !== last) {
        last = text;
        status = s;
        rev++;
      }
      error = null;
      // First look: a device with lights bound, else the first one listed.
      if (!selected || !s.devices.some((d) => d.id === selected)) selected = (s.devices.find((d) => d.bound > 0) ?? s.devices[0])?.id ?? null;
    } catch (e) {
      if (mine === seq) error = toContractError(e).message;
    }
  }

  // The channel changed (a primitive key): read now, then every 2 s while the screen is open.
  $effect(() => {
    if (!targetKey) return;
    untrack(() => {
      selected = null;
      last = '';
      void load();
    });
    const timer = setInterval(() => void load(), POLL_MS);
    return () => clearInterval(timer);
  });

  onMount(() => {
    try {
      noteSeen = localStorage.getItem(FIRST_CONNECT.key) === '1';
    } catch {
      noteSeen = true;
    }
    void devicesApi
      .catalogue()
      .then((c) => (signals = Array.isArray(c.signals) ? c.signals : []))
      .catch(() => {});
    // In the app window: a device came or went, or a light changed: read the list again.
    let stop: (() => void) | null = null;
    let gone = false;
    if (inTauri()) {
      void import('@tauri-apps/api/event')
        .then(({ listen }) => listen(DEVICES_EVENT, () => void load()))
        .then((off) => (gone ? off() : (stop = off)));
    }
    return () => {
      gone = true;
      stop?.();
    };
  });

  function dismissNote() {
    noteSeen = true;
    try {
      localStorage.setItem(FIRST_CONNECT.key, '1');
    } catch {
      // A page without storage shows the note again next time.
    }
  }

  const openPlugins = () => ((app.settingsSection = 'plugins'), app.go('settings'));
  const openTelemetry = (anchor: string | null) => ((app.settingsSection = anchor ?? 'telemetry'), app.go('settings'));
</script>

<div class="grid max-w-[1200px] gap-4">
  <div class="grid gap-1">
    <p class="text-[13px] font-medium" data-testid="devices-channel">{status ? channelLine(status) : target ? `Lights for ${target.channel}` : 'Pick a game channel first.'}</p>
    <p class="text-muted-foreground max-w-[90ch] text-[12px]">{status?.lights_work ? TEXT.about : TEXT.aboutNoLights}</p>
  </div>

  {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}

  {#if status}
    {#if view === 'unavailable' || view === 'store' || view === 'off'}
      <Card.Root>
        <Card.Content class="grid gap-3">
          <p role="status">{view === 'off' ? (status.lights_work ? TEXT.off : TEXT.offNoLights) : view === 'store' ? TEXT.store : TEXT.unavailable}</p>
          {#if view === 'off'}<Button class="min-h-11 justify-self-start" onclick={openPlugins}>{TEXT.openPlugins}</Button>{/if}
        </Card.Content>
      </Card.Root>
    {:else}
      {#if view === 'provider'}
        <Card.Root>
          <Card.Content class="grid gap-3">
            <p role="status">{providerText(status)}</p>
            {#if status.provider.state !== 'unavailable'}
              <Button variant="outline" class="min-h-11 justify-self-start" onclick={() => openTelemetry(status?.provider.setup ?? null)}>{TEXT.openTelemetry}</Button>
            {/if}
          </Card.Content>
        </Card.Root>
      {/if}
      {#if status.load_error}
        <p class="text-destructive text-[12px]" role="alert">The lights saved for {status.channel.channel} were not loaded: {status.load_error}</p>
      {:else if status.read_only}
        <p class="text-warning text-[12px]" role="status">{TEXT.readOnly}</p>
      {/if}
      {#if hasVirpil && !noteSeen}
        <Card.Root>
          <Card.Header>
            <Card.Title class="text-[15px]">{FIRST_CONNECT.title}</Card.Title>
          </Card.Header>
          <Card.Content class="grid gap-2 text-[13px]">
            <p>{status.lights_work ? FIRST_CONNECT.text : TEXT.noLightsYet}</p>
            <Button size="sm" variant="outline" class="min-h-11 justify-self-start" onclick={dismissNote}>Got it</Button>
          </Card.Content>
        </Card.Root>
      {/if}
      {#if !devices.length}
        <Card.Root>
          <Card.Content><p role="status">{TEXT.empty}</p></Card.Content>
        </Card.Root>
      {:else}
        <div class="grid items-start gap-4 md:grid-cols-[minmax(220px,300px)_1fr]">
          <div class="grid gap-4">
            <DeviceList {devices} {selected} onselect={(id) => (selected = id)} />
            {#if target}<CopyLights channel={target} channels={app.channels} readOnly={status.read_only} onchanged={() => void load()} />{/if}
          </div>
          {#if selected && target}
            {#key `${targetKey}|${selected}`}
              <DevicePanel channel={target} device={selected} {status} {signals} {rev} onchanged={() => void load()} />
            {/key}
          {/if}
        </div>
      {/if}
    {/if}
  {:else if !error}
    <p class="text-muted-foreground text-[12px]" role="status">Looking for devices…</p>
  {/if}
</div>
