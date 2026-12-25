<script lang="ts">
  /**
   * The question before sharing starts, from the plugin's row and the relay's own page
   * (`relay.askStart()`): the relay, the data and who can read it. Mounted once in App.svelte.
   * The setup wizard's last step is the same question in its own words.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { startConfirm } from '@/lib/relayplugin';
  import { relay } from '@/lib/stores/relay.svelte';

  const text = $derived(relay.starting && relay.status ? startConfirm(relay.status) : null);
  let busy = $state(false);

  async function start() {
    busy = true;
    try {
      await relay.setSharing(true);
      relay.starting = false;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open={() => !!text, (v) => { if (!v && !busy) relay.starting = false; }}>
  <Dialog.Content
    class="sm:max-w-lg"
    showCloseButton={!busy}
    onCloseAutoFocus={(e: Event) => {
      // Start has become Stop: the focus goes where the question came from.
      e.preventDefault();
      relay.focusBack();
    }}
  >
    {#if text}
      <Dialog.Header>
        <Dialog.Title>{text.title}</Dialog.Title>
        <Dialog.Description>
          {#each text.lines as l (l)}<span class="block">{l}</span>{/each}
        </Dialog.Description>
      </Dialog.Header>
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" disabled={busy} onclick={() => (relay.starting = false)}>Cancel</Button>
        <Button class="min-h-11" disabled={busy} onclick={() => void start()}>{text.confirm}</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
