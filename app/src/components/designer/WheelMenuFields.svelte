<script lang="ts">
  /**
   * The inspector's fields for a wheel menu's slices (lib/designer/wheelMenu.ts): one ring at a time,
   * the groups on the way to it above. Every change is one patch of the element, so Undo takes it
   * back; a change the limits do not allow is a control that is off and says why. The wheel under
   * the list can be tried: its groups open, nothing is sent.
   */
  import type { Snippet } from 'svelte';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import RuleBuilder from './RuleBuilder.svelte';
  import WheelMenuTry from './WheelMenuTry.svelte';
  import { ICONS, MAX_LABEL, MAX_NAME, MAX_SLICES, MIN_SLICES, type Slice, type WheelMenuEl } from '@/lib/designer/panel';
  import { MENU_DEPTH, MENU_SLICES, addSlice, countSlices, isAction, isGroup, moveSlice, patchSlice, putInto, removeSlice, ringAt, ringsUnder, setSlice, takeOut, wrapSlice } from '@/lib/designer/wheelMenu';
  import { designer } from '@/lib/designer/store.svelte';
  import type { Rule } from '@/lib/designer/rules';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  type Words = [id: string, name: string, value: string | undefined, max: number, set: (v: string | undefined) => void];
  type Choose = [id: string, name: string, value: string | undefined, options: readonly string[], set: (v: string | undefined) => void, say?: Record<string, string>, none?: string];
  type Action = [name: string, value: string | undefined, set: (a: string | undefined) => void, optional?: boolean];
  let { el, values, onpatch, readonly = false, words, choose, action }: { el: WheelMenuEl; values: TelemetrySignals | null; onpatch: (patch: Record<string, unknown>, key?: string) => void; readonly?: boolean; words: Snippet<Words>; choose: Snippet<Choose>; action: Snippet<Action> } = $props();

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50 disabled:opacity-60';

  /** The ring shown; one that an Undo took away falls back to the last there is. */
  let path = $state.raw<readonly number[]>([]);
  const ring = $derived(ringAt(el.items, path));
  const total = $derived(countSlices(el.items));
  const crumbs = $derived(ring.path.map((_, i) => ({ path: ring.path.slice(0, i + 1), name: ringAt(el.items, ring.path.slice(0, i + 1)).group?.label ?? '' })));
  const full = $derived(ring.items.length >= MAX_SLICES ? `${MAX_SLICES} at most in a ring` : total >= MENU_SLICES ? `${MENU_SLICES} slices at most` : '');
  const groups = $derived(ring.items.flatMap((s, i) => (isGroup(s) ? [{ i, name: s.label }] : [])));
  /** The pages of your designs, to pick from; any other name can be typed. */
  const pages = $derived([...new Set(designer.designs.flatMap((d) => d.pages.map((p) => p.name)))]);

  const at = (i: number): number[] => [...ring.path, i];
  function put(next: Slice[] | null, key?: string) {
    if (next && !readonly) onpatch({ items: next }, key);
  }
  const edit = (i: number, patch: Record<string, unknown>) => put(patchSlice(el.items, at(i), patch), `items.${at(i).join('.')}.${Object.keys(patch)[0]}`);

  type Does = 'action' | 'page' | 'pages' | 'overview' | 'back' | 'group';
  const DOES: Record<Does, string> = { action: 'Sends a game action', page: 'Opens a page', pages: 'Is every page of the design, a slice each', overview: 'Shows all pages', back: 'Goes back to the page above', group: 'Opens a group' };
  const doesOf = (s: Slice): Does => (isAction(s) ? 'action' : isGroup(s) ? 'group' : 'go' in s ? s.go : 'page');
  function change(i: number, s: Slice, to: Does) {
    const face = { label: s.label, ...(s.icon ? { icon: s.icon } : {}) };
    const next: Slice = to === 'action' ? { ...face, action: 'emote_wave' } : to === 'page' ? { ...face, page: pages[0] ?? 'Main' } : to === 'group' ? { ...face, items: [{ label: 'Wave', action: 'emote_wave' }] } : { ...face, go: to };
    put(setSlice(el.items, at(i), next));
  }
  const deepest = $derived(ring.path.length >= MENU_DEPTH);
</script>

<nav class="flex flex-wrap items-center gap-1 text-[12px]" aria-label="Rings of this wheel">
  <Button size="sm" variant={ring.path.length ? 'outline' : 'secondary'} aria-current={ring.path.length ? undefined : 'true'} onclick={() => (path = [])}>First ring</Button>
  {#each crumbs as c, i (i)}
    <ChevronRight class="size-3.5" aria-hidden="true" />
    <Button size="sm" variant={i === crumbs.length - 1 ? 'secondary' : 'outline'} aria-current={i === crumbs.length - 1 ? 'true' : undefined} onclick={() => (path = c.path)}>{c.name}</Button>
  {/each}
  <span class="text-muted-foreground ml-auto">{total} of {MENU_SLICES} slices</span>
</nav>
{#each ring.items as s, i (i)}
  {@const into = groups.filter((g) => g.i !== i && putInto(el.items, at(i), g.i) !== null)}
  <div class="grid gap-1.5 rounded-md border p-2" data-slice={i}>
    <div class="flex items-center gap-1">
      <span class="min-w-0 flex-1 truncate text-[12.5px] font-semibold">{i + 1}. {s.label}</span>
      <Button size="icon-sm" variant="ghost" aria-label="Move {s.label} up" disabled={readonly || i === 0} onclick={() => put(moveSlice(el.items, at(i), -1))}><ArrowUp aria-hidden="true" /></Button>
      <Button size="icon-sm" variant="ghost" aria-label="Move {s.label} down" disabled={readonly || i === ring.items.length - 1} onclick={() => put(moveSlice(el.items, at(i), 1))}><ArrowDown aria-hidden="true" /></Button>
      <Button size="icon-sm" variant="ghost" aria-label="Remove {s.label}" disabled={readonly || removeSlice(el.items, at(i)) === null} onclick={() => put(removeSlice(el.items, at(i)))}><X aria-hidden="true" /></Button>
    </div>
    <div class="grid grid-cols-2 gap-2">
      {@render words(`${uid}-w-${i}`, 'Words', s.label, MAX_LABEL, (v) => edit(i, { label: v ?? ' ' }))}
      {@render choose(`${uid}-i-${i}`, 'Icon', s.icon, ICONS, (v) => put(patchSlice(el.items, at(i), { icon: v })), {}, isAction(s) ? "The action's" : 'None')}
    </div>
    <div class="grid gap-1">
      <label for="{uid}-d-{i}" class="text-[12px] font-medium">A press</label>
      <select id="{uid}-d-{i}" class={sel} disabled={readonly} value={doesOf(s)} onchange={(e) => change(i, s, e.currentTarget.value as Does)}>
        {#each Object.entries(DOES) as [k, name] (k)}<option value={k} disabled={k === 'group' ? !isGroup(s) && (deepest || total >= MENU_SLICES) : isGroup(s) && countSlices(s.items) > 1}>{name}</option>{/each}
      </select>
    </div>
    {#if isAction(s)}
      {@render action('It sends', s.action, (a) => a && put(patchSlice(el.items, at(i), { action: a })))}
      <RuleBuilder label="In force when" none="Never lit" empty="Never lit." rule={s.when} {values} onchange={(r: Rule | undefined) => put(patchSlice(el.items, at(i), { when: r }))} />
    {:else if isGroup(s)}
      {#if countSlices(s.items) > 1}<p class="text-muted-foreground text-[11.5px]">To make it something else, take its slices out or remove them first.</p>{/if}
      <Button size="sm" variant="outline" class="justify-start" onclick={() => (path = at(i))}><ChevronRight aria-hidden="true" /> Edit its {s.items.length} {s.items.length === 1 ? 'slice' : 'slices'}</Button>
    {:else if 'page' in s}
      <div class="grid gap-1">
        <label for="{uid}-p-{i}" class="text-[12px] font-medium">Page</label>
        <Input id="{uid}-p-{i}" list="{uid}-pages" value={s.page} maxlength={MAX_NAME} disabled={readonly} oninput={(e) => edit(i, { page: e.currentTarget.value.trim() ? e.currentTarget.value : ' ' })} />
      </div>
    {/if}
    <div class="flex flex-wrap gap-1.5">
      {#if ring.path.length}<Button size="sm" variant="ghost" disabled={readonly || takeOut(el.items, at(i)) === null} onclick={() => { const n = takeOut(el.items, at(i)); if (ring.items.length === 1) path = ring.path.slice(0, -1); put(n); }}>Take out of {ring.group?.label}</Button>{/if}
      {#if !deepest && ring.path.length + 1 + ringsUnder(s) <= MENU_DEPTH}<Button size="sm" variant="ghost" disabled={readonly || total >= MENU_SLICES} onclick={() => put(wrapSlice(el.items, at(i), 'Group'))}>Put into a new group</Button>{/if}
      {#if into.length}
        <select class="{sel} w-auto" aria-label="Put {s.label} into a group" disabled={readonly} value="" onchange={(e) => { const g = Number(e.currentTarget.value); e.currentTarget.value = ''; put(putInto(el.items, at(i), g)); }}>
          <option value="">Put into…</option>
          {#each into as g (g.i)}<option value={g.i}>{g.name}</option>{/each}
        </select>
      {/if}
    </div>
  </div>
{/each}
{#if el.items.length <= MIN_SLICES}<p class="text-muted-foreground text-[12px]">The first ring keeps at least two slices: add one before you take one away.</p>{/if}
<datalist id="{uid}-pages">{#each pages as p (p)}<option value={p}></option>{/each}</datalist>
<div class="flex flex-wrap gap-1.5">
  <Button size="sm" variant="outline" disabled={readonly || !!full} onclick={() => put(addSlice(el.items, ring.path, { label: 'Wave', action: 'emote_wave' }))}><Plus aria-hidden="true" /> Action</Button>
  <Button size="sm" variant="outline" disabled={readonly || !!full} onclick={() => put(addSlice(el.items, ring.path, { label: pages[0] ?? 'Main', page: pages[0] ?? 'Main' }))}><Plus aria-hidden="true" /> Page</Button>
  <Button size="sm" variant="outline" disabled={readonly || !!full || deepest || total + 2 > MENU_SLICES} onclick={() => put(addSlice(el.items, ring.path, { label: 'Group', items: [{ label: 'Wave', action: 'emote_wave' }] }))}><Plus aria-hidden="true" /> Group</Button>
  {#if full}<span class="text-muted-foreground self-center text-[12px]">{full}</span>{/if}
</div>
<label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" disabled={readonly} checked={el.drag === true} onchange={(e) => onpatch({ drag: e.currentTarget.checked || undefined })} /> Slide from the centre and let go to press</label>
<p class="text-muted-foreground text-[11.5px]">The first slice is at the top, the rest go round clockwise. Up to {MAX_SLICES} in a ring, {MENU_DEPTH} rings below the first. Pages, groups and Back send nothing to the game.</p>
<div class="grid gap-1">
  <span class="text-[12px] font-medium">Try it: groups open, nothing is sent</span>
  <WheelMenuTry {el} {values} />
</div>
