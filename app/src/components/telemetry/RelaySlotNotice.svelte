<script lang="ts">
  /**
   * After an update from 2.0 to 2.2, above the page and not a dialog (docs/plans/specs/relay-plugin.md
   * section 6): the note that the relay is a plugin now (Install, Not now), and after the install
   * "Use your saved relay settings?". Each until it is answered, once. Neither starts anything.
   */
  import Radio from '@lucide/svelte/icons/radio';
  import { Button } from '@/components/ui/button';
  import { RELAY_PLUGIN } from '@/lib/plugins';
  import { IMPORT_NO, IMPORT_TITLE, IMPORT_YES, NOTE_TEXT, NOTE_TITLE, importText } from '@/lib/relayslot';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { relaySlot } from '@/lib/stores/relaySlot.svelte';

  const ask = $derived(relaySlot.ask);
  const show = $derived(ask ? 'import' : relaySlot.note ? 'note' : null);
</script>

{#if show}
  <section aria-labelledby="relay-slot-title" class="border-info/40 bg-info/5 mb-4 flex flex-wrap items-start gap-x-3 gap-y-2 rounded-lg border px-3 py-2.5 text-[13px]" data-relay-slot={show}>
    <Radio class="text-info mt-0.5 size-4 shrink-0" aria-hidden="true" />
    <div class="grid min-w-0 flex-1 basis-60 gap-0.5 [overflow-wrap:anywhere]" role="status">
      <h2 id="relay-slot-title" class="font-medium">{ask ? IMPORT_TITLE : NOTE_TITLE}</h2>
      <p class="text-muted-foreground text-[12.5px]">{ask ? importText(ask) : NOTE_TEXT}</p>
    </div>
    {#if relaySlot.error && !relaySlot.forgetting}<p class="text-destructive order-last basis-full text-[12.5px]" role="alert">{relaySlot.error}</p>{/if}
    <div class="flex flex-wrap gap-2">
      {#if ask}
        <Button size="sm" class="pointer-coarse:min-h-11" disabled={relaySlot.busy} onclick={() => void relaySlot.answer('use_saved')}>{IMPORT_YES}</Button>
        <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={relaySlot.busy} onclick={() => void relaySlot.answer('start_fresh')}>{IMPORT_NO}</Button>
      {:else}
        <Button size="sm" class="pointer-coarse:min-h-11" disabled={relaySlot.busy || pluginPackages.busy.has(RELAY_PLUGIN)} onclick={() => { void pluginPackages.fromIndex(RELAY_PLUGIN, true); void relaySlot.answer('note_seen'); }}>Install</Button>
        <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={relaySlot.busy} onclick={() => void relaySlot.answer('note_seen')}>Not now</Button>
      {/if}
    </div>
  </section>
{/if}
