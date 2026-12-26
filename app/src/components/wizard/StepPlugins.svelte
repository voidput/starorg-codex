<script lang="ts">
  /**
   * Choose plugins: what the player wants on, each with its one line, the ones that need another
   * indented under it (ticking one ticks what it needs; unticking one unticks what needs it).
   * The stream overlay (OBS) and LAN view are listed here too: app features with their own
   * switch, both needing Live telemetry. Nothing changes until Apply (extrasApply.ts); a row
   * that needs more than its switch says so and is linked from the Apply page.
   */
  import SwitchRow, { SWITCH_INDENT } from '@/components/common/SwitchRow.svelte';
  import { needers, setWish, wanted, type ExtraRow } from './extras';
  import type { Draft } from './draft.svelte';

  let { draft, rows, loading }: { draft: Draft; rows: ExtraRow[]; loading: boolean } = $props();

  /** Top rows: those that need no other row in the list. */
  const top = $derived(rows.filter((r) => !r.requires.some((q) => rows.some((x) => x.id === q))));
  const hint = (r: ExtraRow) => (r.setup ? `${r.description} After setup: ${r.setup}` : r.description);
  const toggle = (id: string, on: boolean) => (draft.extras = setWish(rows, draft.extras, id, on));
</script>

{#snippet row(r: ExtraRow, depth: number)}
  <li class="grid gap-1" data-extra={r.id}>
    <SwitchRow id="extra-{r.id}" label={r.name} hint={hint(r)} checked={wanted(rows, draft.extras, r.id)} onchange={(v) => toggle(r.id, v)} />
    {#if depth < 3 && needers(rows, r.id).length}
      <ul class="grid gap-1 border-l {SWITCH_INDENT}" aria-label="Needs {r.name}">
        {#each needers(rows, r.id) as k (k.id)}{@render row(k, depth + 1)}{/each}
      </ul>
    {/if}
  </li>
{/snippet}

<div class="grid max-w-2xl gap-4">
  <p class="text-muted-foreground">Turn on the parts of StarOrg Codex you want. All of them can be changed later in Settings > Add-ons > Plugins.</p>
  {#if loading && !rows.length}
    <p class="text-muted-foreground" role="status">Reading the plugin list…</p>
  {:else if !rows.length}
    <p class="text-muted-foreground">This build has no plugins to choose. Press Next.</p>
  {:else}
    <ul class="grid gap-2" aria-label="Plugins">
      {#each top as r (r.id)}{@render row(r, 0)}{/each}
    </ul>
    <p class="text-muted-foreground text-[12px]">Nothing here sends data off this PC until you set it up and start it.</p>
  {/if}
</div>
