<script lang="ts">
  /** The new setup, offered once on Home to people who had the app before it (lib/setupOffer.ts). */
  import { Button } from '@/components/ui/button';
  import { SETUP_OFFER } from '@/lib/setupOffer';
  import { app } from '@/lib/stores/app.svelte';
  import { setupOffer } from '@/lib/stores/setupOffer.svelte';

  function dismiss() {
    setupOffer.close();
    // The button is gone with the card: the page keeps the keyboard.
    document.getElementById('main')?.focus();
  }
</script>

{#if setupOffer.show}
  <section aria-labelledby="setup-offer-title" class="border-primary/40 bg-primary/8 mx-auto mb-4 flex max-w-[1240px] flex-wrap items-center gap-x-4 gap-y-2 rounded-lg border px-4 py-3">
    <div class="min-w-0 flex-[1_1_20rem]">
      <h2 id="setup-offer-title" class="text-[14px] font-medium">{SETUP_OFFER.title}</h2>
      <p class="text-muted-foreground mt-1 text-[12.5px]">{SETUP_OFFER.text}</p>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <!-- Opening all of setup also closes the offer for good (App.svelte). -->
      <Button size="sm" class="pointer-coarse:min-h-11" onclick={() => app.openWizard()}>Open setup</Button>
      <Button variant="ghost" size="sm" class="pointer-coarse:min-h-11" onclick={dismiss}>Not now</Button>
    </div>
  </section>
{/if}
