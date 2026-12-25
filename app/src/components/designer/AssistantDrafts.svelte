<script lang="ts">
  /**
   * "Draft from your assistant" on the Cockpits page (docs/plans/specs/mcp-cockpit-designs.md):
   * what an assistant connected over MCP handed in and the player has not decided about, oldest
   * first so that nothing moves when one arrives; and the way back after a Replace, which stays
   * until the next one or until the player says to keep the new version.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Undo from '@lucide/svelte/icons/undo-2';
  import { Button } from '@/components/ui/button';
  import AssistantDraft from './AssistantDraft.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { telemetryApi, type TelemetrySignals } from '@/lib/contract/telemetry';
  import { bringBack, parseBefore } from '@/lib/designer/drafts';
  import { designer } from '@/lib/designer/store.svelte';
  import { fmtDateTime } from '@/lib/format';
  import { drafts } from '@/lib/stores/designDrafts.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { sample, full, onedit }: { sample: TelemetrySignals; full: boolean; onedit: (id: string) => void } = $props();

  const waiting = $derived(drafts.view.drafts);
  const any = $derived(waiting.length > 0);
  const before = $derived(parseBefore(designer.data.before));
  /** The replaced design was deleted since, and there is no room to put it back. */
  const noRoom = $derived(full && before?.kind === 'design' && !designer.designs.some((d) => d.id === before.id));
  let game = $state.raw<ReadonlySet<string> | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (!any) return;
    let live = true;
    telemetryApi
      .actions()
      .then((a) => live && (game = a.actions.length ? new Set(a.actions.map((x) => x.action_name)) : null))
      .catch(() => live && (game = null));
    return () => {
      live = false;
    };
  });

  async function restore() {
    const b = before;
    if (!b) return;
    busy = true;
    const raw = JSON.stringify(designer.data.before);
    try {
      await designer.change(bringBack(b), (l) => JSON.stringify(l.before) === raw);
      toast('success', `Brought back ${b.name}`, 'The version it takes the place of is kept: bring it back the same way.');
    } catch (e) {
      toast('error', 'Not brought back', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function forget() {
    busy = true;
    try {
      await designer.change((l) => ({ ...l, before: null }));
    } catch (e) {
      toast('error', 'Not changed', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

{#if any || drafts.view.too_many || before}
  <section class="grid gap-2" aria-labelledby="assistant-drafts">
    <h2 id="assistant-drafts" class="text-[15px] font-semibold">{any || drafts.view.too_many ? 'Draft from your assistant' : 'Changed by your assistant'} {#if waiting.length > 1}<span class="text-muted-foreground text-[12.5px] font-normal">({waiting.length})</span>{/if}</h2>
    {#if any}<p class="text-muted-foreground text-[12.5px]">Nothing of it is saved until you say so.</p>{/if}
    {#if drafts.view.too_many}
      <p class="text-warning flex items-start gap-1.5 text-[13px]" role="status"><TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> The app's design-drafts folder holds too many other files, so drafts may be missing here. Clear that folder: drafts show again by themselves.</p>
    {/if}
    {#if any}
      <ul class="grid gap-3" aria-label="Drafts that wait">
        {#each waiting as d, i (d.id)}<AssistantDraft draft={d} {sample} {game} {full} startOpen={i === 0} {onedit} />{/each}
      </ul>
    {/if}
    {#if before}
      <div class="dz-box flex flex-wrap items-center gap-x-3 gap-y-2 p-2.5 text-[13px]">
        <span class="min-w-48 flex-1 [overflow-wrap:anywhere]">The version of {before.name} before the last change is kept ({fmtDateTime(new Date(before.at).toISOString())}).</span>
        <div class="flex flex-wrap items-center gap-1">
          <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || noRoom} onclick={() => void restore()}><Undo aria-hidden="true" /> Bring it back</Button>
          <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void forget()}>Forget it</Button>
        </div>
        {#if noRoom}<span class="text-muted-foreground basis-full text-[12.5px]">No room for another design: delete one first.</span>{/if}
      </div>
    {/if}
  </section>
{/if}
