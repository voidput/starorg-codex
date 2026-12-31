<script lang="ts">
  /**
   * "Draft from your assistant" on the Cockpits page (docs/plans/specs/mcp-cockpit-designs.md):
   * what an assistant connected over MCP handed in and the player has not decided about, oldest
   * first so that nothing moves when one arrives; and the way back after a Replace, which stays
   * until the next one or until the player says to keep the new version. The live view of one draft
   * (DraftWorkspace.svelte) takes the place of all of it, and of the page around it (`live`).
   */
  import { tick } from 'svelte';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Undo from '@lucide/svelte/icons/undo-2';
  import { Button } from '@/components/ui/button';
  import AssistantDraft from './AssistantDraft.svelte';
  import DraftWorkspace from './DraftWorkspace.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { DesignDraft } from '@/lib/contract/designDrafts';
  import { telemetryApi, type TelemetrySignals } from '@/lib/contract/telemetry';
  import { bringBack, bringBackShared, bringBackWords, parseBefore } from '@/lib/designer/drafts';
  import { designer } from '@/lib/designer/store.svelte';
  import { fmtDateTime } from '@/lib/format';
  import { drafts } from '@/lib/stores/designDrafts.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { sample, full, onedit, live = $bindable(null) }: { /** The draft whose live view is open. */ live?: string | null; sample: TelemetrySignals; full: boolean; onedit: (id: string, kind: DesignDraft['kind']) => void } = $props();

  const waiting = $derived(drafts.view.drafts);
  const any = $derived(waiting.length > 0);
  const before = $derived(parseBefore(designer.data.before));
  /** The replaced design was deleted since, and there is no room to put it back. */
  const noRoom = $derived(full && !!before?.design && !designer.designs.some((d) => d.id === before.id));
  const words = $derived(before ? bringBackWords(before, designer.data) : null);
  const alsoIn = $derived(before ? bringBackShared(before, designer.data) : []);
  let list = $state<HTMLUListElement | null>(null);
  let heading = $state<HTMLHeadingElement | null>(null);
  let game = $state.raw<ReadonlySet<string> | null>(null);
  let busy = $state(false);
  /** The draft whose live view was open last: its card is open again. */
  let last = $state<string | null>(null);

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

  /**
   * A pressed button that goes with its card leaves the focus nowhere: it moves to the card now in
   * its place (`at`), else to the heading above. `gone`: the draft whose card goes; the list may be
   * read again a moment later, and a closing dialog gives the focus back to a button that is gone.
   */
  async function focusAfter(at: number | null, gone: string | null = null) {
    for (let k = 0; k < 40 && gone !== null && drafts.view.drafts.some((d) => d.id === gone); k++) await new Promise((r) => setTimeout(r, 50));
    await tick();
    for (const ms of [0, 60, 200]) {
      await new Promise((r) => setTimeout(r, ms));
      if (document.activeElement && document.activeElement !== document.body) continue;
      const heads = list && at !== null ? [...list.querySelectorAll<HTMLElement>('[data-draft-head]')] : [];
      const to = heads[at ?? 0] ?? heads.at(-1) ?? heading ?? document.getElementById('page-title');
      if (to && !to.matches('button')) to.tabIndex = -1;
      to?.focus();
    }
  }

  /** Out of the live view: back to the card, with the focus on what opened it; `gone`: its draft was decided about. */
  async function leave(gone: boolean) {
    const id = live;
    const i = waiting.findIndex((d) => d.id === id);
    live = null;
    if (gone || i < 0) return focusAfter(Math.max(0, i), id);
    await tick();
    const btn = list?.querySelector<HTMLElement>(`[data-draft-live="${CSS.escape(id!)}"]`);
    btn?.scrollIntoView({ block: 'center' });
    (btn ?? heading)?.focus({ preventScroll: true });
  }

  async function restore() {
    const b = before;
    const w = words;
    if (!b || !w) return;
    busy = true;
    const raw = JSON.stringify(designer.data.before);
    try {
      await designer.change(bringBack(b), (l) => JSON.stringify(l.before) === raw);
      toast('success', w.title, w.done);
    } catch (e) {
      toast('error', 'Not brought back', toContractError(e).message);
    } finally {
      busy = false;
    }
    if (!designer.data.before) await focusAfter(null);
  }
  async function forget() {
    const name = before?.name ?? '';
    const kept = designer.data.before;
    busy = true;
    try {
      await designer.change((l) => ({ ...l, before: null }));
      // It sits beside Bring it back, and it is the only copy: a slip can be taken back.
      toast('success', `Forgot the kept version of ${name}`, undefined, {
        label: 'Undo',
        run: () =>
          void designer
            .change((l) => ({ ...l, before: kept }), (l) => !l.before)
            .then(() => toast('success', `The version of ${name} is kept again`))
            .catch((e) => toast('error', 'Not kept again', toContractError(e).message)),
      });
    } catch (e) {
      toast('error', 'Not changed', toContractError(e).message);
    } finally {
      busy = false;
    }
    if (!designer.data.before) await focusAfter(null);
  }
</script>

{#if live !== null}
  {#key live}<DraftWorkspace id={live} {sample} {game} {full} {onedit} onback={() => void leave(false)} ondone={() => void leave(true)} />{/key}
{:else if any || drafts.view.too_many || before}
  <section class="grid gap-2" aria-labelledby="assistant-drafts">
    <h2 bind:this={heading} id="assistant-drafts" class="text-[15px] font-semibold outline-none">{any || drafts.view.too_many ? 'Draft from your assistant' : 'Changed by your assistant'} {#if waiting.length > 1}<span class="text-muted-foreground text-[12.5px] font-normal">({waiting.length})</span>{/if}</h2>
    {#if any}<p class="text-muted-foreground text-[12.5px]">Nothing of it is saved until you say so.</p>{/if}
    {#if drafts.view.too_many}
      <p class="text-warning flex items-start gap-1.5 text-[13px]" role="status"><TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> The app's design-drafts folder holds too many other files, so drafts may be missing here. Clear that folder: drafts show again by themselves.</p>
    {/if}
    {#if any}
      <ul bind:this={list} class="grid gap-3" aria-label="Drafts that wait">
        {#each waiting as d, i (d.id)}<AssistantDraft draft={d} {sample} {game} {full} startOpen={i === 0 || d.id === last} {onedit} onlive={() => (live = last = d.id)} ondone={() => void focusAfter(i, d.id)} />{/each}
      </ul>
    {/if}
    {#if before && words}
      <div class="dz-box flex flex-wrap items-center gap-x-3 gap-y-2 p-2.5 text-[13px]">
        <span class="min-w-48 flex-1 [overflow-wrap:anywhere]">{words.line} <span class="text-muted-foreground">{fmtDateTime(new Date(before.at).toISOString())}</span></span>
        <div class="flex flex-wrap items-center gap-1">
          <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || noRoom} onclick={() => void restore()}><Undo aria-hidden="true" /> Bring it back</Button>
          <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void forget()}>Forget it</Button>
        </div>
        {#each alsoIn as s (s.name + s.by.join())}
          <p class="text-warning flex basis-full items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {s.name} is used by {s.by.join(', ')} too: Bring it back changes it there as well.</p>
        {/each}
        {#if noRoom}<span class="text-muted-foreground basis-full text-[12.5px]">No room for another design: delete one first.</span>{/if}
      </div>
    {/if}
  </section>
{/if}
