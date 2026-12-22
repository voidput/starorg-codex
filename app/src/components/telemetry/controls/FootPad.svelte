<script lang="ts">
  /**
   * The on-foot controls (docs/plans/specs/telemetry-interactive-cockpit.md): Mobiglas,
   * Flashlight, Helmet on / off, Starmap, Visor wipe and Inventory, the ones the game lists now
   * (`FOOT_ACTIONS`), as equal lenses on one grid, each with its icon and readable name. Shown
   * on the Cockpit page on foot (beside the vitals) and as the Actions page's "On foot" group
   * (first on foot, after the ship's groups in a ship; the pad's button look there). Every press goes through the window's controls store as on the Actions page
   * (ActionButton.svelte): the same gate, the PC-only and dangerous rules, a phone taps only,
   * inert with its reason as text, the answer's word on the lens for a moment (SENT, REFUSED,
   * NO ANSWER...). The game reports no state for these: no badge.
   */
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import { FOOT_ACTIONS } from '@/lib/actionsPad';
  import { FOOT_ICON as ICON } from '@/lib/cockpit/footIcons';
  import { controls } from '@/lib/stores/controls.svelte';
  import { cn } from '@/lib/utils';

  let {
    label = 'On foot',
    size = 'lens',
    class: klass = '',
    style = undefined,
  }: {
    label?: string;
    /** `lens`: the Cockpit page's lens look; `pad`: the Actions page's buttons (the same look as
     *  every other group there: one cell size, centred, its icon before the name). */
    size?: 'lens' | 'pad';
    class?: string;
    style?: string;
  } = $props();

  const shown = $derived(FOOT_ACTIONS.filter((a) => controls.listed.has(a)));
  // The control states are read while these lenses draw (the presses' answers come with them).
  $effect(() => {
    if (shown.length > 0) return controls.hold();
  });
</script>

{#if shown.length}
  {#if size === 'pad'}
    <section class={cn('foot-pad ap-group grid gap-1.5', klass)} {style} aria-label={label}>
      <h3 class="ap-label text-muted-foreground text-[12px] font-semibold tracking-wide uppercase">{label}</h3>
      <div class="ap-cells grid gap-2">
        {#each shown as a (a)}
          <ActionButton cell={{ kind: 'one', action: a }} size="pad" icon={ICON[a] ?? null} />
        {/each}
      </div>
    </section>
  {:else}
    <section class={cn('foot-pad grid content-start gap-2', klass)} {style} aria-label={label}>
      <h3 class="text-muted-foreground text-[11.5px] font-semibold tracking-wider uppercase">{label}</h3>
      <div class="foot-lenses grid grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-2">
        {#each shown as a (a)}
          <ActionButton cell={{ kind: 'one', action: a }} size="lens" icon={ICON[a] ?? null} />
        {/each}
      </div>
    </section>
  {/if}
{/if}
