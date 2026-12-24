<script lang="ts">
  /** The questions a plugin's switch asks first (lib/stores/pluginSwitch.svelte.ts), mounted once on the Add-ons page. */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import MemoryWarningDialog from '@/components/settings/MemoryWarningDialog.svelte';
  import { MCP_PLUGIN, RELAY_PLUGIN, pluginAnchor } from '@/lib/plugins';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';

  let busy = $state(false);
  const c = $derived(pluginSwitch.confirm);

  async function run() {
    const now = pluginSwitch.confirm;
    if (!now) return;
    busy = true;
    try {
      await now.run();
      // A run may ask the next question (the relay started with Live telemetry off).
      if (pluginSwitch.confirm === now) pluginSwitch.confirm = null;
    } finally {
      busy = false;
    }
  }

  async function mcpOn() {
    const p = plugins.rows.find((x) => x.id === MCP_PLUGIN);
    if (p) await pluginSwitch.set(p, true, true);
    // The dialog stays open with the reason when it was refused.
    if (pluginSwitch.error) throw new Error(pluginSwitch.error);
  }
</script>

<Dialog.Root open={c !== null} onOpenChange={(v) => { if (!v && !busy) pluginSwitch.confirm = null; }}>
  <Dialog.Content
    class="sm:max-w-lg"
    showCloseButton={!busy}
    onCloseAutoFocus={(e: Event) => {
      // Start sharing took the button that opened this away: the relay's switch has the focus.
      if (!pluginSwitch.relayAsked) return;
      pluginSwitch.relayAsked = false;
      e.preventDefault();
      document.getElementById(pluginAnchor(RELAY_PLUGIN))?.focus();
    }}
  >
    {#if c}
      <Dialog.Header>
        <Dialog.Title>{c.text.title}</Dialog.Title>
        <Dialog.Description>
          {#each c.text.lines as l (l)}<span class="block">{l}</span>{/each}
        </Dialog.Description>
      </Dialog.Header>
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" disabled={busy} onclick={() => (pluginSwitch.confirm = null)}>{c.text.confirm.startsWith('Open') ? 'Not now' : 'Cancel'}</Button>
        <Button class="min-h-11" disabled={busy} onclick={() => void run()}>{c.text.confirm}</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
<MemoryWarningDialog bind:open={() => pluginSwitch.mcpAsk, (v) => (pluginSwitch.mcpAsk = v)} what="mcp" onconfirm={mcpOn} />
