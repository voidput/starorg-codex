<script lang="ts">
  /** The rounds of a draft that are kept, newest first. Picking one only looks at it. */
  import type { DesignDraft } from '@/lib/contract/designDrafts';

  let { draft, shown, newest, unreadable, ago, onpick }: { draft: DesignDraft; /** The round drawn. */ shown: number; /** The newest one that can be read. */ newest: number; /** The current round, when it cannot be read. */ unreadable: number | null; ago: (at: number) => string; /** Null: the newest. */ onpick: (round: number | null) => void } = $props();

  const rows = $derived([{ round: draft.round, updated: draft.updated, restored: draft.restored }, ...(Array.isArray(draft.rounds) ? draft.rounds : []).map((r) => ({ ...r, restored: null as number | null }))]);
  const missing = $derived(rows.at(-1)!.round > 1);
</script>

<ul class="grid min-w-0 gap-1" aria-label="Versions of this draft">
  {#each rows as r (r.round)}
    <li>
      <button type="button" class={['focus-visible:ring-ring/60 hover:bg-accent/60 flex w-full min-w-0 items-baseline gap-2 rounded-md border px-2.5 py-1.5 text-left text-[13px] outline-none focus-visible:ring-2 disabled:opacity-60', r.round === shown ? 'border-primary bg-primary/5' : 'border-transparent']} aria-current={r.round === shown ? 'true' : undefined} disabled={r.round === unreadable} onclick={() => onpick(r.round >= newest ? null : r.round)}>
        <span class="font-medium whitespace-nowrap">Version {r.round}</span>
        <span class="text-muted-foreground min-w-0 text-[12px] [overflow-wrap:anywhere]">{r.round === unreadable ? 'cannot be read' : r.restored ? `version ${r.restored} again, ${ago(r.updated)}` : ago(r.updated)}</span>
      </button>
    </li>
  {/each}
</ul>
{#if missing}<p class="text-muted-foreground mt-1 text-[12px]">The five versions before the newest are kept.</p>{/if}
