<script lang="ts">
  /** The question of an app switch pressed in a cockpit (lib/stores/switchAsk.svelte.ts). Mounted once in App.svelte. */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { switchAsks } from '@/lib/stores/switchAsk.svelte';

  const text = $derived(switchAsks.ask?.text ?? null);
</script>

<Dialog.Root bind:open={() => !!text, (v) => { if (!v) switchAsks.close(); }}>
  <Dialog.Content class="sm:max-w-lg" showCloseButton={!switchAsks.busy}>
    {#if text}
      <Dialog.Header>
        <Dialog.Title>{text.title}</Dialog.Title>
        <Dialog.Description>
          {#each text.lines as l (l)}<span class="mb-1.5 block">{l}</span>{/each}
        </Dialog.Description>
      </Dialog.Header>
      {#if switchAsks.error}<p class="text-destructive text-[12.5px]" role="alert">{switchAsks.error}</p>{/if}
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" disabled={switchAsks.busy} onclick={switchAsks.close}>Leave it off</Button>
        <Button class="min-h-11" disabled={switchAsks.busy} onclick={() => void switchAsks.yes()}>{text.confirm}</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
