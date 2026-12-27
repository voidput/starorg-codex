<script lang="ts">
  /**
   * Settings > Look and window: close to tray, minimize to tray, start minimized (`config.toml`
   * `[window]`, all off by default). The tray icon exists only while one of them is on. The
   * Rust side handles the window; without a system tray it closes, minimizes and starts as
   * usual, and this card says so.
   */
  import { onMount } from 'svelte';
  import * as Card from '@/components/ui/card';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { WindowSettings, WindowSettingsRequest } from '@/lib/contract/types';
  import { toast } from '@/lib/stores/toast.svelte';

  let w = $state<WindowSettings | null>(null);
  let busy = $state(false);

  onMount(() => {
    api
      .windowSettings()
      .then((s) => (w = s))
      .catch((e) => toast('error', 'Reading the window settings failed', toContractError(e).message));
  });

  async function set(key: keyof WindowSettingsRequest, on: boolean) {
    if (!w) return;
    const req: WindowSettingsRequest = { close_to_tray: w.close_to_tray, minimize_to_tray: w.minimize_to_tray, start_minimized: w.start_minimized };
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
    <Card.Description>With any of these on, the app shows a tray icon: click it to show or hide the window. While the game overlay is on, the app also has a tray icon; its menu shows or hides the overlay. Closing still quits unless Close to tray is on.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-1">
    {#if w}
      {#if !w.tray_available}
        <p class="text-muted-foreground text-xs">No system tray found on this desktop. Close quits, minimize uses the taskbar, and "Start minimized" starts minimized to the taskbar.</p>
      {/if}
      <SwitchRow id="win-close-tray" label="Close to tray" hint="Closing the window hides it; quit from the tray menu." checked={w.close_to_tray} disabled={busy} onchange={(v) => set('close_to_tray', v)} />
      <SwitchRow id="win-min-tray" label="Minimize to tray" hint="Minimizing hides the window in the tray instead of the taskbar." checked={w.minimize_to_tray} disabled={busy} onchange={(v) => set('minimize_to_tray', v)} />
      <SwitchRow id="win-start-min" label="Start minimized" hint="The app starts without showing its window." checked={w.start_minimized} disabled={busy} onchange={(v) => set('start_minimized', v)}>
        {#snippet details()}<p>All three are off by default. Starting the app with <span class="mono">--minimized</span> does the same once.</p>{/snippet}
      </SwitchRow>
    {/if}
  </Card.Content>
</Card.Root>
