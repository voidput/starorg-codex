<script lang="ts">
  /** Backups: the game text timeline, or the copies of the game's own settings (Settings backup). */
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { Button } from '@/components/ui/button';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import SettingsCopies from '@/components/backups/SettingsCopies.svelte';
  import BackupsScreen from './BackupsScreen.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { settingsBackup } from '@/lib/stores/settingsBackup.svelte';

  // Setup's "Restore the original" opens a dialog of the game text view.
  $effect(() => {
    if (app.restoreForeignFor) settingsBackup.view = 'text';
  });
</script>

<div class="grid gap-3.5">
  <Segmented
    ariaLabel="Backups of"
    bind:value={settingsBackup.view}
    options={[
      { id: 'text', label: 'Game text' },
      { id: 'settings', label: 'Game settings', hint: 'Your settings, keybinds and characters in the game' },
    ]}
  />
  {#if settingsBackup.view === 'settings'}
    <SettingsCopies />
  {:else if app.channel && !app.channel.set_up}
    <FullEmpty icon={Wand} title={`${app.channel.channel} is not set up`}>
      Set up {app.channel.channel} to see its backups. Setup asks before anything is written to the game.
      {#snippet actions()}<Button onclick={() => (app.wizard = true)}><Wand aria-hidden="true" /> Set up {app.channel?.channel}</Button>{/snippet}
    </FullEmpty>
  {:else}
    <BackupsScreen />
  {/if}
</div>
