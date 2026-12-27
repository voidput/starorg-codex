<script lang="ts">
  /**
   * On Cockpit > Joysticks with the game closed: the copy of Settings backup that has the keybinds of
   * the saved order, or that there is none. Only a link: the restore has its own dialog.
   */
  import { Button } from '@/components/ui/button';
  import { settingsBackupApi, type SettingsJoystickCopy } from '@/lib/contract/settingsbackup';
  import type { JoystickSlots } from '@/lib/contract/joysticks';
  import { guard } from '@/lib/loadstate';
  import { SETTINGS_BACKUP_PLUGIN, pluginAnchor } from '@/lib/plugins';
  import { JOYSTICKS, joystickCause, joystickCopyText } from '@/lib/settingsBackup';
  import { app } from '@/lib/stores/app.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { settingsBackup } from '@/lib/stores/settingsBackup.svelte';

  let { view }: { view: JoystickSlots } = $props();

  const phase = $derived(plugins.phase(SETTINGS_BACKUP_PLUGIN));
  /** null: not read yet, or it could not be read. */
  let found = $state.raw<{ copy: SettingsJoystickCopy | null } | null>(null);
  const runs = guard();
  $effect(() => {
    void settingsBackup.rev;
    const channel = view.channel;
    if (phase !== 'on') return;
    const mine = runs.next();
    settingsBackupApi.joysticks(channel).then(
      (copy) => mine() && (found = { copy }),
      () => mine() && (found = null),
    );
    return () => runs.drop();
  });
  function look(c: SettingsJoystickCopy) {
    settingsBackup.restore(c.from, { only: [c.file], note: joystickCause(view) });
  }
  function turnOn() {
    app.settingsSection = pluginAnchor(SETTINGS_BACKUP_PLUGIN);
    app.go('settings');
  }
</script>

{#if phase === 'on' && found}
  <div class="grid gap-1.5 border-t pt-2.5 pl-7.5 text-[13px]" data-joystick-copy={found.copy ? 'found' : 'none'}>
    {#if found.copy}
      {const c = $derived(found.copy)}
      <h3 class="m-0 text-[13px] font-medium">{JOYSTICKS.title}</h3>
      <p class="max-w-[85ch]">{joystickCause(view)}</p>
      <p class="max-w-[85ch]">{joystickCopyText(c.taken_at)}</p>
      <div><Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => look(c)}>{JOYSTICKS.button}</Button></div>
    {:else}
      <p class="text-muted-foreground max-w-[85ch]">{JOYSTICKS.none}</p>
    {/if}
  </div>
{:else if phase === 'off'}
  <p class="text-muted-foreground max-w-[85ch] pl-7.5 text-[12.5px]">{JOYSTICKS.off} <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={turnOn}>Turn it on in Settings</Button></p>
{/if}
