<script lang="ts">
  /**
   * The cockpit's "Ship model" card (docs/plans/specs/cockpit-ship-model.md): a fold under the
   * in-ship body, closed by default and remembered (`SHIP_MODEL_OPEN_KEY`). Nothing loads while it
   * is closed: three.js and the view (`ShipModelView`, a chunk of its own) are imported the first
   * time it opens, and the view mounts only while open, keyed on the channel and the ship, so a
   * close or a new ship disposes it. The model comes from the streaming channel's game files. An unknown ship loads nothing and says so.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { Button } from '@/components/ui/button';
  import { loadOpen, saveOpen } from '@/lib/cardopen';
  import { storage } from '@/lib/finder';
  import { retryingOnce, SHIP_MODEL_OPEN_KEY, shipModelViewKey } from '@/lib/shipmodel';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { cn } from '@/lib/utils';

  let { what, name }: { what: string | null; name: string | null } = $props();

  const store = storage();
  let open = $state(loadOpen(store, SHIP_MODEL_OPEN_KEY, false));
  /** The channel the game streams from (its files hold this build's ship), else the selected one. */
  const target = $derived(telemetry.streaming ?? app.target);
  const tkey = $derived(target ? `${target.install}/${target.channel}` : '');

  // A chunk that failed to load is tried again on the next open, or on "Try again".
  const loadView = retryingOnce(() => import('@/components/telemetry/ShipModelView.svelte'));
  let attempt = $state(0);

  function toggle() {
    open = !open;
    saveOpen(store, SHIP_MODEL_OPEN_KEY, open);
  }
</script>

<section class="ck-model rounded-lg border" aria-labelledby="ck-model-title" data-ship-model-card data-open={open}>
  <h3 id="ck-model-h" class="m-0">
    <button
      type="button"
      aria-expanded={open}
      aria-controls={open ? 'ck-model-body' : undefined}
      class="hover:bg-accent/50 focus-visible:ring-ring/60 flex w-full min-w-0 items-center gap-2 rounded-[inherit] px-3 py-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset"
      onclick={toggle}
    >
      <ChevronRight class={cn('text-muted-foreground size-3.5 shrink-0 transition-transform motion-reduce:transition-none', open && 'rotate-90')} aria-hidden="true" />
      <span id="ck-model-title" class="text-[12.5px] font-semibold">Ship model</span>
      <span class="text-muted-foreground min-w-0 truncate text-[11.5px]">{what ? (name ?? what) : 'Unknown ship'}{#if !open}<span aria-hidden="true">{' · 3D view, loads when opened'}</span>{/if}</span>
    </button>
  </h3>
  {#if open}
    <div id="ck-model-body" class="px-3 pb-3">
      {#if !what}
        <p class="text-muted-foreground text-[12.5px]" data-ship-model-unknown>No model: the game does not name this ship's class.</p>
      {:else if !target}
        <p class="text-muted-foreground text-[12.5px]">Pick a game channel first: the model comes from its game files.</p>
      {:else}
        {#key attempt}
        {#await loadView()}
          <p class="text-muted-foreground flex items-center gap-2 text-[12.5px]"><LoaderCircle class="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />Loading the 3D view…</p>
        {:then mod}
          {#key shipModelViewKey(tkey, what)}
            <mod.default target={target} {what} name={name ?? what} />
          {/key}
        {:catch e}
          <div class="grid justify-items-start gap-2 text-[12.5px]" data-ship-model-chunk-error>
            <p class="text-destructive">Could not load the 3D view: {e instanceof Error ? e.message : String(e)}</p>
            <Button variant="outline" size="xs" onclick={() => attempt++}>Try again</Button>
          </div>
        {/await}
        {/key}
      {/if}
    </div>
  {/if}
</section>
