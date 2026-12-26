<script lang="ts">
  /** The questions a plugin's switch asks first (lib/stores/pluginSwitch.svelte.ts), mounted once on the Add-ons page. */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import MemoryWarningDialog from '@/components/settings/MemoryWarningDialog.svelte';
  import { DEVTOOLS_PLUGIN, MCP_PLUGIN } from '@/lib/plugins';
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
      // A run may ask the next question.
      if (pluginSwitch.confirm === now) pluginSwitch.confirm = null;
    } finally {
      busy = false;
    }
  }

  async function turnOn(id: string) {
    const p = plugins.rows.find((x) => x.id === id);
    if (p) await pluginSwitch.set(p, true, true);
    // The dialog stays open with the reason when it was refused.
    if (pluginSwitch.error) throw new Error(pluginSwitch.error);
  }

  async function optionOn() {
    const ask = pluginSwitch.optionAsk;
    const p = ask ? plugins.rows.find((x) => x.id === ask.id) : undefined;
    if (ask && p) await pluginSwitch.setOption(p, ask.key, true, true);
    if (pluginSwitch.error) throw new Error(pluginSwitch.error);
  }
</script>

<Dialog.Root open={c !== null} onOpenChange={(v) => { if (!v && !busy) pluginSwitch.confirm = null; }}>
  <Dialog.Content class="sm:max-w-lg" showCloseButton={!busy}>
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
<MemoryWarningDialog bind:open={() => pluginSwitch.mcpAsk, (v) => (pluginSwitch.mcpAsk = v)} what="mcp" onconfirm={() => turnOn(MCP_PLUGIN)} />
<MemoryWarningDialog bind:open={() => pluginSwitch.devAsk, (v) => (pluginSwitch.devAsk = v)} what="dev" onconfirm={() => turnOn(DEVTOOLS_PLUGIN)} />
<MemoryWarningDialog bind:open={() => pluginSwitch.optionAsk !== null, (v) => { if (!v) pluginSwitch.optionAsk = null; }} what="model" onconfirm={optionOn} />
