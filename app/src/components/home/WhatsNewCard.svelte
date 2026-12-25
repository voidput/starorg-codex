<script lang="ts">
  /**
   * "What is new in 2.0" at the top of Home, once after an update from 1.x (lib/whatsNew.ts): at
   * most five lines, each a link. It stays, also after a link was used, until it is closed.
   */
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { app } from '@/lib/stores/app.svelte';
  import { whatsNew } from '@/lib/stores/whatsNew.svelte';
  import { WHATS_NEW, type NewLine } from '@/lib/whatsNew';

  function open(to: NewLine['to']) {
    if ('screen' in to) app.go(to.screen);
    else {
      app.settingsSection = to.setting;
      app.go('settings');
    }
  }
  function close() {
    whatsNew.close();
    // The button is gone with the card: the page keeps the keyboard.
    document.getElementById('main')?.focus();
  }
</script>

{#if whatsNew.show}
  <section aria-labelledby="whats-new-title" class="border-primary/40 bg-primary/8 mx-auto mb-4 max-w-[1240px] rounded-lg border px-4 py-3">
    <div class="flex items-center justify-between gap-3">
      <h2 id="whats-new-title" class="text-[14px] font-medium">What is new in 2.0</h2>
      <Button variant="ghost" size="sm" class="pointer-coarse:min-h-11" aria-label="Close What is new in 2.0" onclick={close}><X aria-hidden="true" /> Close</Button>
    </div>
    <ul class="mt-1 grid gap-1 text-[12.5px]">
      {#each WHATS_NEW as n (n.label)}
        <li><Button variant="link" class="h-auto p-0 align-baseline text-[12.5px] pointer-coarse:min-h-11" onclick={() => open(n.to)}>{n.label}</Button>: <span class="text-muted-foreground">{n.text}</span></li>
      {/each}
    </ul>
  </section>
{/if}
