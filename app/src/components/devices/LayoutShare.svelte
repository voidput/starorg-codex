<script lang="ts">
  /**
   * Share one device's lights as a file (devices spec section 8, task D16): Export writes its
   * bindings to a file you pick (never its serial number or your name for it); Import reads a
   * file you pick, says what it would do ("12 lights, replaces the 3 you have on this device")
   * and lists what it leaves out, and changes nothing until you confirm. A file made for another
   * model is refused.
   */
  import * as Card from '@/components/ui/card';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { devicesApi, type LayoutPreview } from '@/lib/contract/devices';
  import type { ChannelRef } from '@/lib/contract/types';
  import { toContractError } from '@/lib/contract/client';
  import { importLine, leftOutText, signalName } from '@/lib/devices';
  import { toast } from '@/lib/stores/toast.svelte';

  let { channel, device, readOnly, onchanged }: { channel: ChannelRef; device: string; readOnly: boolean; onchanged: () => void } = $props();

  let preview = $state<LayoutPreview | null>(null);
  let busy = $state(false);

  async function exportLayout() {
    busy = true;
    try {
      const r = await devicesApi.exportLayout(channel, device);
      if (r.path) toast('success', `Saved ${r.lights === 1 ? '1 light' : `${r.lights} lights`}`, r.path);
    } catch (e) {
      toast('error', 'Could not export the layout', toContractError(e).message);
    } finally {
      busy = false;
    }
  }

  async function importLayout() {
    busy = true;
    try {
      const r = await devicesApi.importLayout(channel, device);
      preview = r.preview;
    } catch (e) {
      toast('error', 'Could not import the layout', toContractError(e).message);
    } finally {
      busy = false;
    }
  }

  async function confirm() {
    const p = preview;
    if (!p) return;
    busy = true;
    try {
      await devicesApi.importLayout(channel, device, p.token);
      preview = null;
      toast('success', 'Layout imported');
      onchanged();
    } catch (e) {
      toast('error', 'Could not import the layout', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

<Card.Root>
  <Card.Header>
    <Card.Title class="text-[15px]">Share these lights</Card.Title>
    <Card.Description>A layout file holds this device's bindings only: never its serial number or your name for it.</Card.Description>
  </Card.Header>
  <Card.Content class="flex flex-wrap gap-2">
    <Button size="sm" variant="outline" class="min-h-11" disabled={busy} onclick={() => void exportLayout()}>Export layout…</Button>
    <Button size="sm" variant="outline" class="min-h-11" disabled={busy || readOnly} onclick={() => void importLayout()}>Import layout…</Button>
  </Card.Content>
</Card.Root>

<Dialog.Root open={preview !== null} onOpenChange={(v) => { if (!v && !busy) preview = null; }}>
  <Dialog.Content class="sm:max-w-lg">
    {#if preview}
      <Dialog.Header>
        <Dialog.Title>Import this layout{preview.model ? ` for ${preview.model}` : ''}?</Dialog.Title>
        <Dialog.Description>{importLine(preview)}</Dialog.Description>
      </Dialog.Header>
      {#if preview.skipped.length}
        <div class="grid gap-1 text-[12px]">
          <p>Left out:</p>
          <ul class="list-disc pl-4">
            {#each preview.skipped as s, i (i)}
              <li><span class="mono">{s.output}</span> · {signalName(s.signal)} <span class="mono text-muted-foreground">{s.signal}</span>: {leftOutText(s.why)}</li>
            {/each}
          </ul>
        </div>
      {/if}
      {#each preview.warnings as w, i (i)}<p class="text-warning text-[12px]">{w}</p>{/each}
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" disabled={busy} onclick={() => (preview = null)}>Cancel</Button>
        <Button class="min-h-11" disabled={busy} onclick={() => void confirm()}>Replace the lights</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
