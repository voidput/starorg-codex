<script lang="ts">
  /**
   * Tones (docs/plans/specs/v2-panel-designer.md 3.1): a value turned into ok, caution, warning or
   * dim by `above`, `below`, `between` or `is`, first match wins, 8 at most. With none set, the
   * signal's own defaults apply (caution amber, major red), so a new element is right as dropped.
   * A tone is never colour alone: the panel shows its word with it.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { MAX_TONES, TONES, type Tone, type ToneRule } from '@/lib/designer/panel';
  import { choicesFor } from '@/lib/designer/ruleEdit';
  import type { SignalDef } from '@/lib/designer/signals';

  let { tones, def, onchange }: { tones: ToneRule[] | undefined; def: SignalDef | undefined; onchange: (t: ToneRule[] | undefined) => void } = $props();

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  const TONE_WORDS: Record<Tone, string> = { ok: 'OK', warn: 'Caution', danger: 'Warning', dim: 'Dim' };
  type Op = 'above' | 'below' | 'between' | 'is';
  const list = $derived(tones ?? []);
  const choices = $derived(choicesFor(def));
  const numeric = $derived(!!def && (def.kind.t === 'number' || def.kind.t === 'count'));

  const opOf = (t: ToneRule): Op => ('above' in t ? 'above' : 'below' in t ? 'below' : 'between' in t ? 'between' : 'is');
  const num = (v: string, fallback: number) => (v.trim() !== '' && Number.isFinite(Number(v)) ? Number(v) : fallback);

  function set(i: number, t: ToneRule | null) {
    const next = list.map((x, k) => (k === i ? t : x)).filter((x): x is ToneRule => !!x);
    onchange(next.length ? next : undefined);
  }
  function withOp(t: ToneRule, op: Op): ToneRule {
    const tone = t.tone;
    if (op === 'between') return { tone, between: [0, 1] };
    if (op === 'is') return { tone, is: choices?.[0] ?? 'ON' };
    const v = 'above' in t ? t.above : 'below' in t ? t.below : 0;
    return op === 'above' ? { tone, above: v } : { tone, below: v };
  }
  function add() {
    const t: ToneRule = numeric ? { tone: 'warn', above: def?.kind.t === 'number' && def.kind.max !== null ? def.kind.max * 0.8 : 0 } : { tone: 'warn', is: choices?.[0] ?? 'ON' };
    onchange([...list, t]);
  }
</script>

<div class="grid gap-1.5" role="group" aria-label="Tones">
  {#if !list.length}
    <p class="text-muted-foreground text-[12px]">The signal's own tones apply (caution amber, warning red).</p>
  {/if}
  {#each list as t, i (i)}
    <div class="flex flex-wrap items-center gap-1.5">
      <label class="sr-only" for="{uid}-tone-{i}">Tone</label>
      <select id="{uid}-tone-{i}" class={sel} value={t.tone} onchange={(e) => set(i, { ...t, tone: e.currentTarget.value as Tone })}>
        {#each TONES as tn (tn)}<option value={tn}>{TONE_WORDS[tn]}</option>{/each}
      </select>
      <span class="text-muted-foreground text-[12px]">when</span>
      <label class="sr-only" for="{uid}-op-{i}">Test</label>
      <select id="{uid}-op-{i}" class={sel} value={opOf(t)} onchange={(e) => set(i, withOp(t, e.currentTarget.value as Op))}>
        {#if numeric}<option value="above">above</option><option value="below">below</option><option value="between">between</option>{/if}
        <option value="is">is</option>
      </select>
      {#if 'between' in t}
        <label class="sr-only" for="{uid}-a-{i}">From</label>
        <Input id="{uid}-a-{i}" type="number" class="h-8 w-20" value={t.between[0]} onchange={(e) => set(i, { tone: t.tone, between: [Math.min(num(e.currentTarget.value, 0), t.between[1]), Math.max(num(e.currentTarget.value, 0), t.between[1])] })} />
        <label class="sr-only" for="{uid}-b-{i}">To</label>
        <Input id="{uid}-b-{i}" type="number" class="h-8 w-20" value={t.between[1]} onchange={(e) => set(i, { tone: t.tone, between: [Math.min(t.between[0], num(e.currentTarget.value, 1)), Math.max(t.between[0], num(e.currentTarget.value, 1))] })} />
      {:else if 'is' in t && choices}
        <label class="sr-only" for="{uid}-v-{i}">Value</label>
        <select id="{uid}-v-{i}" class={sel} value={String(t.is)} onchange={(e) => set(i, { tone: t.tone, is: choices.find((c) => String(c) === e.currentTarget.value) ?? t.is })}>
          {#each choices as c (String(c))}<option value={String(c)}>{typeof c === 'boolean' ? (c ? 'yes' : 'no') : c}</option>{/each}
        </select>
      {:else if 'is' in t}
        <label class="sr-only" for="{uid}-v-{i}">Value</label>
        <Input id="{uid}-v-{i}" class="h-8 w-24" value={String(t.is)} onchange={(e) => set(i, { tone: t.tone, is: numeric ? num(e.currentTarget.value, 0) : e.currentTarget.value.slice(0, 64) })} />
      {:else}
        <label class="sr-only" for="{uid}-v-{i}">Value</label>
        <Input id="{uid}-v-{i}" type="number" class="h-8 w-24" value={'above' in t ? t.above : 'below' in t ? t.below : 0} onchange={(e) => set(i, 'above' in t ? { tone: t.tone, above: num(e.currentTarget.value, t.above) } : { tone: t.tone, below: num(e.currentTarget.value, 'below' in t ? t.below : 0) })} />
      {/if}
      <Button size="icon-sm" variant="ghost" aria-label="Remove tone {i + 1}" onclick={() => set(i, null)}><X aria-hidden="true" /></Button>
    </div>
  {/each}
  <div><Button size="sm" variant="ghost" disabled={list.length >= MAX_TONES} onclick={add}><Plus aria-hidden="true" /> Tone</Button></div>
</div>
