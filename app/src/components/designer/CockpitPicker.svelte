<script lang="ts">
  /**
   * The overlay editor's cockpit guides (lib/designer/cockpitZones.ts): which ship's instruments to
   * keep clear of, and the field of view they are drawn for: the game's own, or typed when its file
   * says none. A guide only: nothing of it is saved with the overlay.
   */
  import { untrack } from 'svelte';
  import { Input } from '@/components/ui/input';
  import { COCKPIT_SHIPS, PICTURED_FOV, fovHint, fovLimits, fovShown, fovStored } from '@/lib/designer/cockpitZones';
  import { app } from '@/lib/stores/app.svelte';
  import { cockpitGuide as g } from '@/lib/stores/cockpitGuide.svelte';

  let { canvas, class: klass = '' }: { /** The overlay's canvas: the shape of the screen while the monitor is not known. */ canvas: { w: number; h: number }; class?: string } = $props();

  const ships = Object.entries(COCKPIT_SHIPS);
  /** The game's number goes with the shape of the monitor, whatever canvas is edited. */
  const screen = $derived(g.screen ?? canvas);
  const shown = $derived(g.fov === null ? null : fovShown(g.fov, screen));
  const limits = $derived(fovLimits(screen));
  const asks = $derived(!!g.ship && g.game === null);
  /** What stands in the field is no number the game can have. */
  let refused = $state(false);
  const uid = $props.id();

  // Again with another channel, and when the player comes back from the game's options.
  $effect(() => {
    void app.targetKey;
    void g.ship;
    untrack(() => void g.read());
  });
  // The field is new, or shows another number.
  $effect(() => {
    void asks;
    void shown;
    refused = false;
  });
  /** A number the game cannot have is not used: it stays in the field, and the line beside it says why. */
  function typed(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    const empty = !el.value.trim() && !el.validity.badInput;
    const v = empty ? null : fovStored(Number(el.value), screen);
    refused = v === null && !empty;
    if (refused) return;
    g.typed = v;
    el.value = String(shown ?? '');
  }
</script>

<svelte:window onfocus={() => void g.read()} />

<div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[12px]" data-cockpit-guides>
  <label class="flex items-center gap-1.5" title="Marks where the ship's own instruments are. Only here: never saved, never in the game or on stream">Cockpit guides
    <select class={klass} value={g.ship ?? ''} onchange={(e) => g.pick(e.currentTarget.value)}>
      <option value="">None</option>
      {#each ships as [id, s] (id)}<option value={id}>{s.name}</option>{/each}
    </select>
  </label>
  {#if asks}
    <label class="flex items-center gap-1.5">Field of view
      <Input type="number" class="h-8 w-20" min={limits[0]} max={limits[1]} placeholder={String(PICTURED_FOV)} value={shown ?? ''} onchange={typed} aria-invalid={refused ? 'true' : undefined} aria-describedby="{uid}-hint" data-cockpit-fov />
    </label>
    <span id="{uid}-hint" class={refused ? 'text-destructive' : 'text-muted-foreground'} aria-live="polite">{fovHint({ unread: g.unread, refused, screen })}</span>
  {:else if g.ship && shown !== null}
    <span class="text-muted-foreground" data-cockpit-fov>Field of view {shown}, read from the game</span>
  {/if}
</div>
