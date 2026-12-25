<script lang="ts">
  /**
   * Bind in one click (devices spec section 12): search the signal catalogue, grouped by family,
   * with the "Not confirmed in game yet" tag; clicking a signal saves the binding with the
   * defaults. Identity signals are not offered (they cannot light a device in this version).
   * The app's Dialog locks the page scroll while it is open.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Input } from '@/components/ui/input';
  import type { SignalInfo } from '@/lib/contract/devices';
  import { NOT_CONFIRMED, pickerGroups, signalName } from '@/lib/devices';

  let {
    open = $bindable(false),
    signals,
    light,
    busy = false,
    onpick,
  }: { open: boolean; signals: SignalInfo[]; light: string; busy?: boolean; onpick: (id: string) => void } = $props();

  let query = $state('');
  const groups = $derived(pickerGroups(signals, query));
  $effect(() => {
    if (!open) query = '';
  });
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="flex max-h-[85vh] flex-col sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title>What should {light} show?</Dialog.Title>
      <Dialog.Description>Pick a signal. The light follows its defaults; Customise changes them afterwards.</Dialog.Description>
    </Dialog.Header>
    <label class="grid gap-1 text-[12px]">
      <span>Search signals</span>
      <Input type="search" bind:value={query} placeholder="gear, shields, missile…" class="min-h-11" />
    </label>
    <div class="min-h-0 flex-1 overflow-y-auto pr-1" role="region" aria-label="Signals">
      {#each groups as g (g.family)}
        <section class="mb-3" aria-labelledby="pick-{g.family}">
          <h3 id="pick-{g.family}" class="text-muted-foreground mb-1 text-[11px] font-semibold tracking-wide uppercase">{g.label}</h3>
          <ul class="grid gap-1">
            {#each g.signals as s (s.id)}
              <li>
                <button
                  type="button"
                  class="hover:bg-accent/60 focus-visible:ring-ring/60 flex min-h-11 w-full flex-wrap items-center gap-x-2 rounded-md border px-3 py-1.5 text-left outline-none focus-visible:ring-2 disabled:opacity-50"
                  disabled={busy}
                  onclick={() => onpick(s.id)}
                >
                  <span>{signalName(s.id)}</span>
                  <span class="mono text-muted-foreground text-[11px]">{s.id}</span>
                  {#if !s.verified}<span class="text-warning ml-auto rounded border px-1.5 text-[11px]">{NOT_CONFIRMED}</span>{/if}
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {:else}
        <p class="text-muted-foreground text-[12px]">No signal matches “{query}”.</p>
      {/each}
    </div>
  </Dialog.Content>
</Dialog.Root>
