<script lang="ts">
  /**
   * Mining: the channel's ore targets (lib/stores/miningTargets.svelte.ts), added from the
   * Blueprints plan ("Mine these") or a mineral's detail. Each with the SCU the plan needs and
   * the lowest quality it asks for; a target no mineral of this build matches says so. Picking
   * one opens the mineral; nothing here is sent anywhere.
   */
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import type { MineralSummary } from '@/lib/contract/types';
  import { targetFor } from '@/lib/miningTargets';
  import { miningTargets } from '@/lib/stores/miningTargets.svelte';
  import { int } from '@/lib/format';

  let {
    scope,
    minerals,
    onmineral,
  }: {
    /** `install/channel`. */
    scope: string;
    /** Every mineral of the build (not the filtered list). */
    minerals: MineralSummary[];
    onmineral: (id: string) => void;
  } = $props();

  const targets = $derived(miningTargets.of(scope));
  const rows = $derived(
    targets.map((t) => ({ t, m: (Array.isArray(minerals) ? minerals : []).find((m) => targetFor([t], m.name, m.refined)) ?? null })),
  );
  const scu = (n: number) => (n >= 10 ? int(Math.round(n)) : String(Math.round(n * 100) / 100));
</script>

{#if targets.length}
  <section class="bg-card grid gap-1.5 rounded-lg border px-3 py-2.5" aria-labelledby="mining-targets-title">
    <div class="flex items-center gap-2">
      <Crosshair class="text-primary size-3.5" aria-hidden="true" />
      <h2 id="mining-targets-title" class="eyebrow text-muted-foreground m-0 flex-1">Targets</h2>
      <Button variant="link" size="sm" class="h-auto p-0 text-[12px]" onclick={() => miningTargets.clear(scope)}>Clear</Button>
    </div>
    <ul class="flex flex-wrap gap-1.5">
      {#each rows as { t, m } (t.key)}
        <li class="bg-muted/50 flex items-center gap-1 rounded-md border py-0.5 pr-0.5 pl-2 text-[12px]">
          {#if m}
            <button type="button" class="hover:underline" onclick={() => onmineral(m.id)}>{t.name}</button>
          {:else}
            <span class="text-muted-foreground" title="No mineable resource of this build has this name">{t.name} (not in this build)</span>
          {/if}
          {#if t.scu !== null}<span class="text-muted-foreground tabular-nums">{scu(t.scu)} SCU</span>{/if}
          {#if t.min_quality !== null && t.min_quality > 0}<span class="text-muted-foreground tabular-nums" title="The lowest quality the plan asks for">q{int(t.min_quality)}+</span>{/if}
          <Button variant="ghost" size="icon" class="size-5" aria-label="Remove {t.name} from targets" onclick={() => miningTargets.remove(scope, t.key)}><X class="size-3" aria-hidden="true" /></Button>
        </li>
      {/each}
    </ul>
  </section>
{/if}
