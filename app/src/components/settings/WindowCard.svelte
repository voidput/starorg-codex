<script lang="ts">
  /**
   * Settings > Look and window: start with the PC (the system's own entry, src-tauri/src/autostart.rs),
   * close to tray, minimize to tray, start minimized (`config.toml` `[window]`), all off by default.
   * The tray icon exists only while one of the last three needs it. The
   * Rust side handles the window; without a system tray it closes, minimizes and starts as
   * usual, and this card says so.
   */
  import { onMount } from 'svelte';
  import * as Card from '@/components/ui/card';
  import Segmented from '@/components/common/Segmented.svelte';
  import SwitchRow, { SWITCH_INDENT } from '@/components/common/SwitchRow.svelte';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import { AUTOSTART_LABEL, autostartLine } from '@/lib/autostart';
  import { api, toContractError } from '@/lib/contract/client';
  import type { AutostartStatus, WindowSettings, WindowSettingsRequest } from '@/lib/contract/types';
  import { toast } from '@/lib/stores/toast.svelte';

  let w = $state<WindowSettings | null>(null);
  let auto = $state<AutostartStatus | null>(null);
  let busy = $state(false);

  onMount(() => {
    api
      .windowSettings()
      .then((s) => (w = s))
      .catch((e) => toast('error', 'Reading the window settings failed', toContractError(e).message));
    api
      .autostartStatus()
      .then((s) => (auto = s))
      .catch((e) => toast('error', 'Reading the startup setting failed', toContractError(e).message));
  });

  async function setAuto(on: boolean) {
    busy = true;
    try {
      auto = await api.setAutostart(on);
    } catch (e) {
      toast('error', 'The startup setting was not changed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }

  async function set(key: keyof WindowSettingsRequest, on: boolean) {
    if (!w) return;
    const req: WindowSettingsRequest = { close_to_tray: w.close_to_tray, minimize_to_tray: w.minimize_to_tray, start_minimized: w.start_minimized, start_to_taskbar: w.start_to_taskbar };
    req[key] = on;
    busy = true;
    try {
      w = await api.setWindowSettings(req);
    } catch (e) {
      toast('error', 'Saving the window settings failed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

<Card.Root id="window">
  <Card.Header>
    <Card.Title tabindex={-1} class="focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2">Window</Card.Title>
    <Card.Description>How the app starts and closes. A tray icon shows while one of these or the game overlay needs it: click it to show or hide the window. Closing quits unless Close to tray is on.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-1">
    {#if auto}
      <SwitchRow id="win-autostart" label={AUTOSTART_LABEL} hint={autostartLine(auto).text} checked={auto.state === 'on'} disabled={busy || !auto.available} onchange={setAuto} />
    {/if}
    {#if w}
      {#if !w.tray_available}
        <p class="text-muted-foreground text-xs">No system tray found on this desktop. Close quits, minimize uses the taskbar, and "Start minimized" starts minimized to the taskbar.</p>
      {/if}
      <SwitchRow id="win-close-tray" label="Close to tray" hint="Closing the window hides it; quit from the tray menu." checked={w.close_to_tray} disabled={busy} onchange={(v) => set('close_to_tray', v)} />
      <SwitchRow id="win-min-tray" label="Minimize to tray" hint="Minimizing hides the window in the tray instead of the taskbar." checked={w.minimize_to_tray} disabled={busy} onchange={(v) => set('minimize_to_tray', v)} />
      <SwitchRow id="win-start-min" label="Start minimized" hint="The app starts without showing its window." checked={w.start_minimized} disabled={busy} onchange={(v) => set('start_minimized', v)}>
        {#snippet details()}<p>All of these are off by default. Starting the app with <span class="mono">--minimized</span> does the same once.</p>{/snippet}
      </SwitchRow>
      {#if w.start_minimized && w.tray_available}
        <div class={SWITCH_INDENT}>
          <Segmented ariaLabel="Start minimized" size="sm" value={w.start_to_taskbar ? 'taskbar' : 'tray'} disabled={busy} onchange={(v) => set('start_to_taskbar', v === 'taskbar')} options={[{ id: 'tray', label: 'In the tray' }, { id: 'taskbar', label: 'On the taskbar' }]} />
        </div>
      {/if}
    {/if}
    <SetupLink only="startup" label="Set up starting with your PC" />
  </Card.Content>
</Card.Root>
