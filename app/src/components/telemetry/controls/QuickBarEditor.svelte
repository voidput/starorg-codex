<script lang="ts">
  /**
   * The quick bar's editor sheet (docs/plans/specs/telemetry-interactive-cockpit.md, 2.2): the set
   * picked (Default, or one per context) as an ordered list with Move up / Move down / Remove,
   * "Add action" with a search over the game's list grouped by Flight, Combat, Ship and All, "Copy
   * from default" and "Reset". Buttons only, so keyboard and touch work alike (no drag needed).
   * Every change is saved at once (lib/stores/quickbar.svelte.ts); "Copy from default" and
   * "Reset to built-in" offer Undo (the list before, kept in memory for this sheet). Labels
   * always come from the action ids: nothing here sets a name or an icon. On a device, actions
   * pressed on the PC only cannot be added.
   *
   * Keyboard: after Move up / Move down focus stays on the moved row's same button (its other
   * one at the ends); after Remove it goes to the next row's Remove, else the previous row's,
   * else the search. One status line (always there) says what changed.
   */
  import { tick, untrack } from 'svelte';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import X from '@lucide/svelte/icons/x';
  import Sheet from '@/components/common/Sheet.svelte';
  import { BAR_MAX, BAR_SETS, CONTEXT_WORD, SET_WORD, SET_WORD_OF, setGroupOf, setsOf, unknownCategories, type BarSetId, type ControlSetId } from '@/lib/cockpit/controlSets';
  import { addAction, barOf, hasOwnSet, moveDown, moveUp, removeAt, setOf, type BarSurface } from '@/lib/cockpit/store';
  import { CONTROL_GROUP_LABEL, humanName } from '@/lib/telemetry';
  import { NO_ACTIONS_YET } from '@/lib/actionsPad';
  import { app } from '@/lib/stores/app.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { quickBars } from '@/lib/stores/quickbar.svelte';

  let { open = $bindable(false), surface, initialSet }: { open: boolean; surface: BarSurface; initialSet: BarSetId } = $props();

  const uid = $props.id();
  let set = $state<BarSetId>('default');
  let query = $state('');
  /** What the last change did, for screen readers (and the "full" note). */
  let said = $state('');
  /** The list before a Copy or Reset, for Undo; null when there is nothing to undo. */
  let undo = $state<{ set: BarSetId; list: string[] | null; what: string } | null>(null);
  let sheetEl = $state<HTMLElement | null>(null);
  // Only on opening: the bar's shown set follows the game context, but the set being edited
  // never changes under a finger (initialSet is read untracked, so a context change does not
  // run this again and switch the set, clear the search or drop Undo).
  $effect(() => {
    if (open) {
      set = untrack(() => initialSet);
      query = '';
      said = '';
      undo = null;
    }
  });

  const bar = $derived(barOf(quickBars.doc, surface));
  const list = $derived(setOf(bar, set));
  const own = $derived(hasOwnSet(bar, set));
  const full = $derived(list.length >= BAR_MAX);
  const remote = $derived(controls.kind === 'remote');
  const save = (next: readonly string[] | null) => quickBars.setList(surface, set, next);

  /** Focus a row's button by action id and op after the list redrew; `fallback` when the row is gone. */
  async function focusRow(a: string | null, op: 'up' | 'down' | 'remove', fallback?: () => HTMLElement | null) {
    await tick();
    const root = sheetEl?.closest('[role="dialog"]') ?? document;
    const el = a ? root.querySelector<HTMLElement>(`[data-row="${a}"] [data-op="${op}"]`) : null;
    (el ?? fallback?.() ?? null)?.focus();
  }

  function move(i: number, by: -1 | 1) {
    const a = list[i];
    if (!a) return;
    const to = i + by;
    if (to < 0 || to >= list.length) return;
    save(by < 0 ? moveUp(list, i) : moveDown(list, i));
    said = `${rowName(a)} moved to ${to + 1} of ${list.length}.`;
    // At an end the same button is inert: its other one.
    const op = by < 0 ? (to === 0 ? 'down' : 'up') : to === list.length - 1 ? 'up' : 'down';
    void focusRow(a, op);
  }

  function remove(i: number) {
    const a = list[i];
    if (!a) return;
    const next = removeAt(list, i);
    save(next);
    said = `${rowName(a)} removed.`;
    const to = next[i] ?? next[i - 1] ?? null;
    void focusRow(to, 'remove', () => sheetEl?.closest('[role="dialog"]')?.querySelector<HTMLElement>('[data-add-search]') ?? null);
  }

  /** Copy or Reset: the list before is kept for Undo. */
  function replace(next: readonly string[] | null, what: string) {
    undo = { set, list: own ? [...list] : null, what };
    save(next);
    said = `${what}. Undo is next to it.`;
  }

  function undoLast() {
    if (!undo) return;
    const u = undo;
    undo = null;
    set = u.set;
    quickBars.setList(surface, u.set, u.list);
    said = `${u.what} undone.`;
  }

  /** The name a row shows: "Mode: NAV" for a set action, "Gear: Toggle landing system" for one
   *  with a state, the action's name otherwise. Always from the id: nothing here is free text. */
  function rowName(a: string): string {
    const g = setGroupOf(a);
    if (g) return `${CONTROL_GROUP_LABEL[g] ?? humanName(g)}: ${SET_WORD_OF[a] ?? humanName(a)}`;
    const v = controls.view(a);
    return v.state ? `${v.name}: ${humanName(a)}` : humanName(a);
  }

  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const acts = (controls.list?.actions ?? []).filter((a) => !q || a.action_name.includes(q) || a.category.includes(q) || humanName(a.action_name).toLowerCase().includes(q));
    const by: Record<ControlSetId, string[]> = { flight: [], combat: [], ship: [], all: [] };
    for (const a of acts) {
      const g = controls.index.byAction.get(a.action_name)?.group ?? null;
      // Each action once, under its first set (All for the rest).
      by[setsOf(g, a.category)[0]!].push(a.action_name);
    }
    return (['flight', 'combat', 'ship', 'all'] as const).map((s) => ({ set: s, actions: by[s].sort((x, y) => humanName(x).localeCompare(humanName(y))) })).filter((g) => g.actions.length);
  });
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  const unknown = $derived(unknownCategories(controls.list?.actions ?? []));

  const CONTEXT_HINT: Record<Exclude<BarSetId, 'default'>, string> = { foot: 'on foot', flight: 'flying', combat: 'in combat (a gunner seat or a weapons mode)', ground: 'in a ground vehicle', mining: 'mining', salvage: 'salvaging' };

  const btn = 'bg-card focus-visible:ring-ring/60 inline-flex min-h-11 min-w-11 items-center justify-center gap-1.5 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2 aria-disabled:opacity-50';
</script>

<Sheet bind:open title="Edit quick bar" description="Pick a set, then order its buttons. Changes are saved at once." width="w-[min(560px,100vw)] max-h-none">
  <div class="grid gap-4 text-[14px]" bind:this={sheetEl}>
    <!-- One status line, always there: what the last change did. -->
    <p class="sr-only" role="status" aria-live="polite" data-editor-status>{said}</p>
    <label class="grid gap-1">
      <span class="text-muted-foreground text-[13px]">Set</span>
      <select class="bg-card focus-visible:ring-ring/60 h-11 rounded-lg border px-3 text-[14px] outline-none focus-visible:ring-2" bind:value={set}>
        {#each BAR_SETS as s (s)}
          <option value={s}>{CONTEXT_WORD[s]}</option>
        {/each}
      </select>
      <span class="text-muted-foreground text-[13px]">{set === 'default' ? 'Shown when a context has no list of its own.' : `Shown while you are ${CONTEXT_HINT[set]}.`}</span>
    </label>
    <p class="text-muted-foreground text-[13px]">
      {own ? 'Your own list.' : 'The built-in list.'} A context without its own list shows Default. {list.length} of {BAR_MAX}.
    </p>

    <section aria-labelledby="{uid}-list" class="grid gap-2">
      <h3 id="{uid}-list" class="text-[15px] font-semibold">Buttons in this set</h3>
      {#if list.length === 0}
        <p class="text-muted-foreground">No buttons. Add some below.</p>
      {:else}
        <ol class="grid gap-1.5">
          {#each list as a, i (a)}
            {@const v = controls.view(a)}
            {@const name = rowName(a)}
            {@const pcOnlyHere = remote && (v.dangerous || controls.pcOnly.includes(a))}
            <li class="flex flex-wrap items-center gap-2 rounded-lg border px-2 py-1.5" data-row={a}>
              <span class="min-w-0 flex-1 basis-40">
                <span class="block [overflow-wrap:anywhere]">{i + 1}. {name}</span>
                {#if pcOnlyHere}<span class="text-destructive block text-[12px]">On the PC only: shown, never pressed from here</span>
                {:else if v.dangerous}<span class="text-destructive block text-[12px]">Asks first, every time</span>
                {:else if controls.list && !controls.listed.has(a)}<span class="text-muted-foreground block text-[12px]">Not listed by the game now (kept, not shown)</span>{/if}
              </span>
              <span class="flex gap-1.5">
                <button type="button" class={btn} data-op="up" aria-label="Move {name} up" aria-disabled={i === 0 || undefined} onclick={() => move(i, -1)}><ArrowUp class="size-4" aria-hidden="true" /></button>
                <button type="button" class={btn} data-op="down" aria-label="Move {name} down" aria-disabled={i === list.length - 1 || undefined} onclick={() => move(i, 1)}><ArrowDown class="size-4" aria-hidden="true" /></button>
                <button type="button" class={btn} data-op="remove" aria-label="Remove {name}" onclick={() => remove(i)}><X class="size-4" aria-hidden="true" /></button>
              </span>
            </li>
          {/each}
        </ol>
      {/if}
      <div class="flex flex-wrap gap-2">
        {#if set !== 'default'}
          <button type="button" class={btn} onclick={() => replace(setOf(bar, 'default'), `${CONTEXT_WORD[set]}: copied from Default`)}>Copy from default</button>
        {/if}
        <button type="button" class={btn} aria-disabled={!own || undefined} onclick={() => own && replace(null, `${CONTEXT_WORD[set]}: reset to built-in`)}>Reset to built-in</button>
        {#if undo && undo.set === set}
          <button type="button" class={btn} data-undo onclick={undoLast}>Undo</button>
        {/if}
      </div>
    </section>

    <section aria-labelledby="{uid}-add" class="grid gap-2">
      <h3 id="{uid}-add" class="text-[15px] font-semibold">Add action</h3>
      <input data-add-search class="bg-card focus-visible:ring-ring/60 h-11 rounded-lg border px-3 text-[14px] outline-none focus-visible:ring-2" placeholder="Search the game's actions" aria-label="Search the game's actions" bind:value={query} />
      {#if full}<p class="text-warning text-[13px]">This set is full ({BAR_MAX}). Remove one to add another.</p>{/if}
      {#if !controls.list}
        <p class="text-muted-foreground">The game's actions show here once they can be read.</p>
      {:else if groups.length === 0}
        <p class="text-muted-foreground">{controls.list.actions.length ? 'Nothing matches.' : NO_ACTIONS_YET}</p>
      {:else}
        {#each groups as g (g.set)}
          <div class="grid gap-1" role="group" aria-label={SET_WORD[g.set]}>
            <h4 class="text-muted-foreground text-[12px] font-semibold tracking-wide uppercase">{SET_WORD[g.set]}</h4>
            <ul class="grid gap-1 sm:grid-cols-2">
              {#each g.actions as a (a)}
                {@const inList = list.includes(a)}
                {@const danger = controls.dangerous.includes(a)}
                <li>
                  <button
                    type="button"
                    class="{btn} w-full justify-between text-left {danger ? 'border-destructive/60 text-destructive' : ''}"
                    aria-disabled={inList || full || undefined}
                    onclick={() => {
                      if (inList || full) return;
                      save(addAction(list, a));
                      said = `${rowName(a)} added, ${list.length} of ${BAR_MAX}.${list.length >= BAR_MAX ? ' This set is full.' : ''}`;
                    }}
                  >
                    <span class="[overflow-wrap:anywhere]">{rowName(a)}{danger ? ' (asks first)' : ''}</span>
                    <span class="text-muted-foreground shrink-0 text-[12px]">{inList ? 'Added' : 'Add'}</span>
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
        {#if remote && controls.pcOnly.length}
          <p class="text-muted-foreground text-[13px]">Pressed on the PC only, not offered here: {controls.pcOnly.map(humanName).join(', ')}.</p>
        {/if}
      {/if}
      {#if internal && unknown.length}
        <p class="mono text-muted-foreground text-[12px]">Dev: categories not in the set table: {unknown.join(', ')} ({unknown.length})</p>
      {/if}
    </section>
    {#if quickBars.newer}
      <p class="text-warning text-[13px]" role="status">A newer version of the app saved these bars: the built-in ones show here and changes are not saved.</p>
    {:else if quickBars.unsaved}
      <p class="text-warning text-[13px]" role="status">The change could not be saved; it holds in this window only.</p>
    {/if}
  </div>
  {#snippet footer()}
    <button type="button" class={btn} onclick={() => (open = false)}>Done</button>
  {/snippet}
</Sheet>
