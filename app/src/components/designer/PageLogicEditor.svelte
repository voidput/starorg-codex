<script lang="ts">
  /**
   * Page logic of a screen design (docs/plans/specs/v2-panel-designer.md 8): "when ... show ..."
   * rows built from pickers (the rule builder), first match wins, then the default page; a wait
   * before switching so the page does not flicker. A new design starts with the built-in list
   * (today's Follow table, every row to the first page). lib/designer/pageLogic.ts evaluates it.
   * An overlay design has the same logic (`surface`), worked out by the app for its stream.
   */
  import { pageWords } from '@/lib/designer/pageGroups';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import RuleBuilder from './RuleBuilder.svelte';
  import { FOLLOW_RULES, MAX_LOGIC_RULES, WAIT_MS_MAX, builtinLogic, type PageLogic } from '@/lib/designer/pageLogic';
  import type { Rule } from '@/lib/designer/rules';
  import { ruleWords } from '@/lib/designer/ruleEdit';

  let { design, surface = 'screen', onchange }: { design: { pages: { id: string; name: string }[]; logic?: PageLogic }; surface?: 'screen' | 'overlay'; onchange: (l: PageLogic | undefined, key?: string) => void } = $props();

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  const logic = $derived(design.logic);
  const first = $derived(design.pages[0]!.id);
  let note = $state('');

  /** The built-in context a row's rule is, if it is one unchanged ("Quantum travel"...). */
  const builtinName = (r: Rule) => FOLLOW_RULES.find((f) => JSON.stringify(f.when) === JSON.stringify(r))?.label ?? null;

  function set(patch: Partial<PageLogic>, key?: string) {
    if (!logic) return;
    onchange({ ...logic, ...patch }, key);
  }
  function move(i: number, d: number) {
    if (!logic) return;
    const j = i + d;
    if (j < 0 || j >= logic.rules.length) return;
    const rules = [...logic.rules];
    const [r] = rules.splice(i, 1);
    rules.splice(j, 0, r!);
    set({ rules });
  }
</script>

<section class="dz-box grid gap-2 p-2.5" aria-labelledby="{uid}-h">
  <div class="flex flex-wrap items-center gap-2">
    <h3 id="{uid}-h" class="flex-1 text-[13px] font-semibold">Page logic: which page shows from what you do</h3>
    {#if logic}
      <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" checked={logic.on} onchange={(e) => set({ on: e.currentTarget.checked })} /> Follow what I'm doing</label>
      <Button size="sm" variant="ghost" onclick={() => onchange(builtinLogic(first))}><RotateCcw aria-hidden="true" /> Built-in list</Button>
    {:else}
      <Button size="sm" variant="outline" onclick={() => onchange(builtinLogic(first))}>Start from the built-in list</Button>
    {/if}
  </div>
  {#if !logic}
    <p class="text-muted-foreground text-[12.5px]">No page logic: {surface === 'overlay' ? 'the first page always shows.' : 'the page stays where it is picked.'}</p>
  {:else}
    <p class="text-muted-foreground text-[12px]">The first row that holds picks its page; none: the default page.{#if surface === 'screen'} A page picked by hand on the screen pauses following until what you do changes.{/if}</p>
    <ol class="grid gap-2">
      {#each logic.rules as r, i (i)}
        <li class="grid gap-1.5 rounded-md border p-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-[12.5px] font-semibold">{i + 1}. When</span>
            {#if builtinName(r.when)}<span class="text-muted-foreground text-[11.5px]">({builtinName(r.when)})</span>{/if}
            <span class="flex-1"></span>
            <label for="{uid}-p-{i}" class="text-[12.5px]">show</label>
            <select id="{uid}-p-{i}" class={sel} value={r.page} onchange={(e) => set({ rules: logic.rules.map((x, k) => (k === i ? { ...x, page: e.currentTarget.value } : x)) })}>
              {#each design.pages as p (p.id)}<option value={p.id}>{pageWords(design.pages, p.id)}</option>{/each}
            </select>
            <Button size="icon-sm" variant="ghost" aria-label="Move row {i + 1} up" disabled={i === 0} onclick={() => move(i, -1)}><ChevronUp aria-hidden="true" /></Button>
            <Button size="icon-sm" variant="ghost" aria-label="Move row {i + 1} down" disabled={i === logic.rules.length - 1} onclick={() => move(i, 1)}><ChevronDown aria-hidden="true" /></Button>
            <Button size="icon-sm" variant="ghost" aria-label="Remove row {i + 1}: {ruleWords(r.when)}" onclick={() => set({ rules: logic.rules.filter((_, k) => k !== i) })}><X aria-hidden="true" /></Button>
          </div>
          <RuleBuilder
            label="Row {i + 1}: when"
            rule={r.when}
            onchange={(w: Rule | undefined) => {
              if (!w) {
                note = 'A row needs a condition: remove the row instead.';
                return;
              }
              note = '';
              set({ rules: logic.rules.map((x, k) => (k === i ? { ...x, when: w } : x)) });
            }}
          />
        </li>
      {/each}
    </ol>
    <p class="text-warning text-[12px]" aria-live="polite">{note}</p>
    <div class="flex flex-wrap items-end gap-3">
      <Button size="sm" variant="outline" disabled={logic.rules.length >= MAX_LOGIC_RULES} onclick={() => set({ rules: [...logic.rules, { when: { signal: 'game.on_foot', is: true }, page: first }] })}><Plus aria-hidden="true" /> Row</Button>
      <div class="grid gap-1">
        <label for="{uid}-def" class="text-[12px] font-medium">Otherwise show</label>
        <select id="{uid}-def" class={sel} value={logic.default ?? first} onchange={(e) => set({ default: e.currentTarget.value })}>
          {#each design.pages as p (p.id)}<option value={p.id}>{pageWords(design.pages, p.id)}</option>{/each}
        </select>
      </div>
      <div class="grid gap-1">
        <label for="{uid}-wait" class="text-[12px] font-medium">Wait before switching (ms)</label>
        <Input id="{uid}-wait" type="number" class="h-8 w-28" min="0" max={WAIT_MS_MAX} step="100" value={logic.wait_ms} onchange={(e) => set({ wait_ms: Math.max(0, Math.min(WAIT_MS_MAX, Math.round(Number(e.currentTarget.value) || 0))) })} />
      </div>
      <span class="text-muted-foreground text-[11.5px]">{logic.rules.length} of {MAX_LOGIC_RULES} rows</span>
    </div>
  {/if}
</section>
