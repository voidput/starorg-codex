<script lang="ts">
  /**
   * "Show when" (docs/plans/specs/v2-panel-designer.md 3.2): one rule built from pickers. Groups
   * ("all of" / "any of") hold conditions; a condition is a signal, an operator and a value. The
   * caps (4 levels, a condition counting as one; 16 conditions) disable the controls that would
   * pass them, with the reason beside them. lib/designer/ruleEdit.ts makes every edit.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import SignalPicker from './SignalPicker.svelte';
  import { RULE_MAX_LEAVES, type Rule, type RuleLeaf } from '@/lib/designer/rules';
  import { OP_WORDS, addInto, canAdd, childrenOf, choicesFor, defaultLeaf, groupKind, isGroup, leafParts, makeLeaf, opsFor, removeNode, ruleLeafCount, setGroupKind, setNode, type LeafOp, type RulePath } from '@/lib/designer/ruleEdit';
  import { signalDef } from '@/lib/designer/signals';
  import { signalWords } from '@/lib/designer/catalog';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { rule, onchange, label, values = null, none = 'Always show', empty = 'Always shown.' }: { rule: Rule | undefined; onchange: (r: Rule | undefined) => void; label: string; values?: TelemetrySignals | null; /** The button that clears it; null where a rule is needed. */ none?: string | null; /** Words while there is none. */ empty?: string } = $props();

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  let picking = $state<{ path: RulePath; add: boolean; group?: 'all' | 'any' } | null>(null);
  let note = $state('');

  const leaves = $derived(rule ? ruleLeafCount(rule) : 0);

  function apply(next: Rule | null | undefined, why = 'That would pass the limits (4 levels, 16 conditions).') {
    if (next === null) {
      note = why;
      return;
    }
    note = '';
    onchange(next);
  }

  function picked(id: string) {
    const p = picking;
    picking = null;
    if (!p) return;
    const leaf = defaultLeaf(id, signalDef(id));
    if (p.add) apply(addInto(rule, p.path, leaf, p.group));
    else if (rule) {
      const old = leafParts(nodeLeaf(p.path)!);
      const keep = makeLeaf(id, old.op, old.value);
      apply(setNode(rule, p.path, keep && opsFor(signalDef(id)).includes(old.op) ? keep : leaf));
    }
  }

  function nodeLeaf(path: RulePath): RuleLeaf | null {
    let n: Rule | undefined = rule;
    for (const i of path) n = n && isGroup(n) ? childrenOf(n)[i] : undefined;
    return n && !isGroup(n) ? n : null;
  }

  function setLeaf(path: RulePath, leaf: RuleLeaf | null) {
    if (!rule || !leaf) {
      note = 'That value does not fit the condition.';
      return;
    }
    apply(path.length ? setNode(rule, path, leaf) : leaf);
  }

  function changeOp(path: RulePath, l: RuleLeaf, op: LeafOp) {
    const p = leafParts(l);
    const def = signalDef(p.signal);
    const choices = choicesFor(def);
    const value = op === 'between' ? [0, 100] : op === 'is' || op === 'not' ? (choices?.[0] ?? (typeof p.value === 'number' ? p.value : 'ON')) : typeof p.value === 'number' ? p.value : 0;
    setLeaf(path, makeLeaf(p.signal, op, value));
  }

  const pathKey = (p: RulePath) => (p.length ? p.join('-') : 'root');
</script>

{#snippet leafRow(l: RuleLeaf, path: RulePath)}
  {@render leafBody(l, path, leafParts(l), signalDef(l.signal))}
{/snippet}

{#snippet leafBody(l: RuleLeaf, path: RulePath, p: ReturnType<typeof leafParts>, def: ReturnType<typeof signalDef>)}
  <div class="flex flex-wrap items-center gap-1.5 rounded-md border px-2 py-1.5" role="group" aria-label="Condition: {signalWords(p.signal)} {OP_WORDS[p.op]}">
    <Button size="sm" variant="outline" class="max-w-[12rem] truncate" aria-label="Signal: {signalWords(p.signal)}. Change" onclick={() => (picking = { path, add: false })}>{signalWords(p.signal)}</Button>
    <label class="sr-only" for="{uid}-op-{pathKey(path)}">Operator</label>
    <select id="{uid}-op-{pathKey(path)}" class={sel} value={p.op} onchange={(e) => changeOp(path, l, e.currentTarget.value as LeafOp)}>
      {#each opsFor(def) as op (op)}<option value={op}>{OP_WORDS[op]}</option>{/each}
    </select>
    {#if p.op === 'between'}
      {@render between(path, p.signal, p.value as [number, number])}
    {:else if (p.op === 'is' || p.op === 'not') && choicesFor(def)}
      <label class="sr-only" for="{uid}-v-{pathKey(path)}">Value</label>
      <select id="{uid}-v-{pathKey(path)}" class={sel} value={String(p.value)} onchange={(e) => setLeaf(path, makeLeaf(p.signal, p.op, (choicesFor(def) ?? []).find((c) => String(c) === e.currentTarget.value)))}>
        {#each choicesFor(def) ?? [] as c (String(c))}<option value={String(c)}>{typeof c === 'boolean' ? (c ? 'yes' : 'no') : c}</option>{/each}
      </select>
    {:else}
      <label class="sr-only" for="{uid}-v-{pathKey(path)}">Value</label>
      <Input
        id="{uid}-v-{pathKey(path)}"
        type={typeof p.value === 'number' || p.op === 'above' || p.op === 'below' ? 'number' : 'text'}
        class="h-8 w-24"
        value={String(p.value)}
        onchange={(e) => setLeaf(path, makeLeaf(p.signal, p.op, p.op === 'above' || p.op === 'below' || typeof p.value === 'number' ? Number(e.currentTarget.value) : e.currentTarget.value))}
      />
    {/if}
    {#if def && 'unit' in def.kind && def.kind.unit}<span class="text-muted-foreground text-[11.5px]">{def.kind.unit}</span>{/if}
    <Button size="icon-sm" variant="ghost" aria-label="Remove this condition" onclick={() => rule && apply(removeNode(rule, path))}><X aria-hidden="true" /></Button>
  </div>
{/snippet}

{#snippet between(path: RulePath, signal: string, pair: [number, number])}
  <label class="sr-only" for="{uid}-a-{pathKey(path)}">From</label>
  <Input id="{uid}-a-{pathKey(path)}" type="number" class="h-8 w-20" value={pair[0]} onchange={(e) => setLeaf(path, makeLeaf(signal, 'between', [e.currentTarget.value, pair[1]]))} />
  <span class="text-muted-foreground text-[12px]">and</span>
  <label class="sr-only" for="{uid}-b-{pathKey(path)}">To</label>
  <Input id="{uid}-b-{pathKey(path)}" type="number" class="h-8 w-20" value={pair[1]} onchange={(e) => setLeaf(path, makeLeaf(signal, 'between', [pair[0], e.currentTarget.value]))} />
{/snippet}

{#snippet node(r: Rule, path: RulePath)}
  {#if isGroup(r)}
    <div class="grid gap-1.5 rounded-md border border-dashed p-2" role="group" aria-label="{groupKind(r) === 'all' ? 'All of' : 'Any of'} these">
      <div class="flex flex-wrap items-center gap-1.5">
        <label class="sr-only" for="{uid}-g-{pathKey(path)}">Group</label>
        <select id="{uid}-g-{pathKey(path)}" class={sel} value={groupKind(r)} onchange={(e) => apply(setGroupKind(rule!, path, e.currentTarget.value as 'all' | 'any'))}>
          <option value="all">All of these hold</option>
          <option value="any">Any of these holds</option>
        </select>
        {#if path.length}<Button size="icon-sm" variant="ghost" aria-label="Remove this group" onclick={() => apply(removeNode(rule!, path))}><X aria-hidden="true" /></Button>{/if}
      </div>
      {#each childrenOf(r) as c, i (i)}
        {@render node(c, [...path, i])}
      {/each}
      <div class="flex flex-wrap gap-1.5">
        <Button size="sm" variant="ghost" disabled={!canAdd(rule, path)} onclick={() => (picking = { path, add: true })}><Plus aria-hidden="true" /> Condition</Button>
        <Button size="sm" variant="ghost" disabled={!canAdd(rule, path, true)} onclick={() => (picking = { path, add: true, group: 'any' })}><Plus aria-hidden="true" /> Group</Button>
      </div>
    </div>
  {:else}
    {@render leafRow(r, path)}
  {/if}
{/snippet}

<div class="grid gap-1.5" role="group" aria-label={label}>
  {#if !rule}
    <p class="text-muted-foreground text-[12px]">{empty}</p>
    <div><Button size="sm" variant="outline" onclick={() => (picking = { path: [], add: true })}><Plus aria-hidden="true" /> Add a condition</Button></div>
  {:else}
    {@render node(rule, [])}
    <div class="flex flex-wrap items-center gap-2">
      {#if !isGroup(rule)}<Button size="sm" variant="ghost" disabled={!canAdd(rule, [])} onclick={() => (picking = { path: [], add: true })}><Plus aria-hidden="true" /> Another condition</Button>{/if}
      {#if none}<Button size="sm" variant="ghost" onclick={() => apply(undefined)}>{none}</Button>{/if}
      <span class="text-muted-foreground text-[11.5px]">{leaves} of {RULE_MAX_LEAVES} conditions</span>
    </div>
  {/if}
  <p class="text-warning text-[12px]" aria-live="polite">{note}</p>
</div>

<SignalPicker bind:open={() => picking !== null, (v) => !v && (picking = null)} title="Condition on which signal?" plugins={false} {values} current={picking && !picking.add ? nodeLeaf(picking.path)?.signal ?? null : null} onpick={picked} />
