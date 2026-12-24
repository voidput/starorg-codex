<script lang="ts">
  /**
   * Settings > Add-ons > Plugins > Live telemetry > Game log watches (docs/user-guide.md#game-log-watches):
   * up to eight patterns of the user's own, matched against each new line of Game.log. Panels,
   * alert sounds, overlays and device lights use a watch by its number. Test reads the current
   * log once and shows the newest matching lines here only; closing the form drops them.
   */
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { telemetryApi, type TelemetryLogWatch, type TelemetryLogWatches, type TelemetryLogWatchResult } from '@/lib/contract/telemetry';
  import { WATCH_ACTIVE_DEFAULT_S, nextSlot, patternProblem, resultText } from '@/lib/logWatches';
  import { clockText } from '@/lib/telemetryAlerts';
  import { tick } from 'svelte';

  let { view, reading, onchange }: { view: TelemetryLogWatches | null; /** "Read Game.log events" is on. */ reading: boolean; onchange: (v: TelemetryLogWatches) => void } = $props();

  const uid = $props.id();
  let edit = $state<TelemetryLogWatch | null>(null);
  let isNew = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let result = $state.raw<TelemetryLogWatchResult | null>(null);
  let nameBox = $state<HTMLInputElement | null>(null);
  let addBtn = $state<HTMLButtonElement | null>(null);

  const free = $derived(view ? nextSlot(view) : null);
  const problem = $derived(edit && view ? patternProblem(edit.pattern, view) : null);

  async function open(w: TelemetryLogWatch | null) {
    if (!w && free === null) return;
    isNew = !w;
    edit = w ? { ...w } : { slot: free!, name: '', pattern: '', active_s: WATCH_ACTIVE_DEFAULT_S };
    error = null;
    result = null;
    await tick();
    nameBox?.focus();
  }
  async function close() {
    edit = null;
    result = null;
    error = null;
    await tick();
    addBtn?.focus();
  }
  async function run(f: () => Promise<void>) {
    busy = true;
    error = null;
    try {
      await f();
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }
  const save = () =>
    run(async () => {
      if (!edit) return;
      onchange(await telemetryApi.saveLogWatch({ ...edit, active_s: Math.round(Number(edit.active_s)) || 0 }));
      await close();
    });
  const remove = (slot: number) => run(async () => onchange(await telemetryApi.removeLogWatch(slot)));
  const test = () =>
    run(async () => {
      if (!edit) return;
      const pattern = edit.pattern;
      const r = await telemetryApi.testLogWatch(pattern);
      // Typed on meanwhile: that answer is about another pattern.
      if (edit?.pattern === pattern) result = r;
    });
</script>

<p class="text-muted-foreground text-[13px]">Watch the game's log for a text of your own. Panels, alert sounds and lights can then use the watch by its number. Only that a line matched, how often and when leaves the watch, never the line. Watches stay on this PC and are not part of a shared design.</p>
{#if !reading}<p class="text-[13px]">Watches work while Live telemetry and its <strong>Read Game.log events</strong> are on.</p>{/if}
{#if view}
  {#if view.watches.length}
    <ul class="divide-y rounded-lg border">
      {#each view.watches as w (w.slot)}
        <li class="flex flex-wrap items-center gap-x-3 gap-y-1 px-3 py-2 text-[13px]">
          <span class="text-muted-foreground shrink-0 tabular-nums">Watch {w.slot}</span>
          <span class="min-w-0 flex-1 basis-48"><span class="font-medium break-words">{w.name}</span> <code class="text-muted-foreground text-[12px] break-all">{w.pattern}</code></span>
          <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy} aria-label={`Edit watch ${w.slot}, ${w.name}`} onclick={() => void open(w)}><Pencil aria-hidden="true" /> Edit</Button>
          <ConfirmButton variant="ghost" class="pointer-coarse:min-h-11" confirmLabel="Remove? What uses it goes blank" disabled={busy} onconfirm={() => void remove(w.slot)}><Trash aria-hidden="true" /> Remove</ConfirmButton>
        </li>
      {/each}
    </ul>
  {/if}
  {#if edit}
    <form class="grid gap-3 rounded-lg border p-3" aria-label={isNew ? `New watch ${edit.slot}` : `Edit watch ${edit.slot}`} onsubmit={(e) => (e.preventDefault(), void save())}>
      <div class="grid gap-1">
        <label class="text-[12px] font-medium" for="{uid}-n">Name of watch {edit.slot}</label>
        <Input id="{uid}-n" bind:ref={nameBox} bind:value={edit.name} maxlength={40} class="pointer-coarse:min-h-11" autocomplete="off" />
      </div>
      <div class="grid gap-1">
        <label class="text-[12px] font-medium" for="{uid}-p">Text to look for</label>
        <Input id="{uid}-p" bind:value={edit.pattern} oninput={() => (result = null)} maxlength={view.pattern_max} class="font-mono pointer-coarse:min-h-11" autocomplete="off" spellcheck={false} aria-describedby="{uid}-ph" />
        <p id="{uid}-ph" class="text-muted-foreground text-[12px]">Plain text as it is in the log, upper and lower case as written. Use * for any text in between.</p>
      </div>
      <div class="grid gap-1">
        <label class="text-[12px] font-medium" for="{uid}-s">Stays active for (seconds)</label>
        <Input id="{uid}-s" type="number" min={1} max={view.active_max_s} step={1} bind:value={edit.active_s} class="w-28 pointer-coarse:min-h-11" />
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button type="submit" size="sm" class="pointer-coarse:min-h-11" disabled={busy || !edit.name.trim() || !!problem}>Save</Button>
        <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || !!problem} onclick={() => void test()}>Test against Game.log</Button>
        <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={() => void close()}>Cancel</Button>
        {#if problem && edit.pattern}<span class="text-muted-foreground text-[12px]">{problem}</span>{/if}
      </div>
      <div role="status" class="grid gap-1 text-[13px]">
        {#if result}
          <p>{resultText(result, clockText)}</p>
          {#if result.lines.length}
            <p class="text-muted-foreground text-[12px]">The newest matching lines. Shown only here and not kept.</p>
            <ol class="bg-muted/40 max-h-48 overflow-auto rounded-md border p-2 font-mono text-[12px]">
              {#each result.lines as l, i (i)}<li class="break-all">{l.t_ms === null ? '' : `${clockText(l.t_ms)} `}{l.text}</li>{/each}
            </ol>
          {/if}
        {/if}
      </div>
    </form>
  {:else}
    <div class="flex flex-wrap items-center gap-2">
      <Button bind:ref={addBtn} size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || free === null} onclick={() => void open(null)}><Plus aria-hidden="true" /> Add a watch</Button>
      {#if free === null}<span class="text-muted-foreground text-[12px]">All {view.max} are in use.</span>{/if}
    </div>
  {/if}
{/if}
{#if error}<p role="alert" class="text-destructive text-[13px]">{error}</p>{/if}
