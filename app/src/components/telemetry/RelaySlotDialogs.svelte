<script lang="ts">
  /**
   * The relay plugin's own questions, mounted once in App.svelte: a relay on the user's own network
   * or on this PC (`relay.addressAsk`), and "Remove saved relay sign-in" (`relaySlot.forgetting`).
   * Cancel has the focus.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { toContractError } from '@/lib/contract/client';
  import { FORGET_SAVED, addressConfirm } from '@/lib/relayslot';
  import { relay } from '@/lib/stores/relay.svelte';
  import { relaySlot } from '@/lib/stores/relaySlot.svelte';

  const kind = $derived(relay.addressAsk ? 'address' : relaySlot.forgetting ? 'forget' : null);
  const text = $derived(relay.addressAsk ? addressConfirm(relay.addressAsk) : relaySlot.forgetting ? FORGET_SAVED : null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let cancelRef = $state<HTMLElement | null>(null);
  $effect(() => {
    void kind;
    error = null;
  });

  function close() {
    if (busy) return;
    if (kind === 'address') void relay.answerAddress(false);
    else relaySlot.forgetting = false;
  }
  async function yes() {
    busy = true;
    error = null;
    try {
      if (kind === 'address') await relay.answerAddress(true);
      else {
        await relaySlot.forgetSaved();
        error = relaySlot.error;
      }
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open={() => !!text, (v) => { if (!v) close(); }}>
  <Dialog.Content
    class="sm:max-w-lg"
    showCloseButton={!busy}
    onOpenAutoFocus={(e: Event) => {
      e.preventDefault();
      cancelRef?.focus();
    }}
  >
    {#if text}
      <Dialog.Header>
        <Dialog.Title class="[overflow-wrap:anywhere]">{text.title}</Dialog.Title>
        <Dialog.Description class="[overflow-wrap:anywhere]">{#each text.lines as l (l)}<span class="block">{l}</span>{/each}</Dialog.Description>
      </Dialog.Header>
      {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" bind:ref={cancelRef} disabled={busy} onclick={close}>Cancel</Button>
        <Button class="min-h-11" disabled={busy} onclick={() => void yes()}>{text.confirm}</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
