<script lang="ts">
  /**
   * The look editor (docs/plans/specs/v2-panel-designer.md 5.2): every token group on the left
   * (colour, shape, type, effects, frame, variants), a live preview of a fixed sample page on the
   * right with the contrast figures beside it. `checkLook`'s failures sit beside the tokens that
   * cause them; Save waits until none is left. Undo / Redo 50 steps. A look styles display
   * surfaces only, never the app's own screens.
   */
  import { onDestroy, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import Redo2 from '@lucide/svelte/icons/redo-2';
  import Save from '@lucide/svelte/icons/save';
  import Copy from '@lucide/svelte/icons/copy';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import * as Dialog from '@/components/ui/dialog';
  import LookPreview from './LookPreview.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import { BACKDROPS, COLOUR_TOKENS, CORNERS, FACES, FRAMES, KEY_FACES, FRAME_MARKS, GLOW_ON, MAX_ACCENTS, MAX_LOOK_NAME, MAX_RAIL_COLORS, MIN_ACCENTS, MOTIONS, OFF_ON, RAILS, RANGES, SEE_THROUGH, SPREADS, TITLE_AT, VARIANTS, checkLook, type Look, type LookPalette } from '@/lib/designer/look';
  import { TOKEN_WORDS, alphaOf, contrastFigures, failureWords, failuresByToken, setToken, withAlpha } from '@/lib/designer/lookEdit';
  import { canRedo, canUndo, record, redo, seal, startHistory, undo, type History } from '@/lib/designer/history';
  import { copyName, freshId, sameJson } from '@/lib/designer/editor';
  import { lookIdsInUse, putLook } from '@/lib/designer/layouts';
  import { exportLook, type ShareFile } from '@/lib/designer/share';
  import { sampleValues } from '@/lib/designer/viewer';
  import { overlaySample } from '@/lib/designer/overlayUse';
  import { designer, DesignerConflict } from '@/lib/designer/store.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { cn } from '@/lib/utils';

  let { id, start, readonly = false, from = 'built-in', onclose, onduplicate }: { id: string | null; start: Look; readonly?: boolean; from?: string; onclose: () => void; onduplicate: (l: Look) => void } = $props();

  const uid = $props.id();
  let origin = $state.raw<Look>(untrack(() => start));
  let hist = $state.raw<History<Look>>(startHistory(untrack(() => start)));
  const look = $derived(hist.now);
  let savedId = $state<string | null>(untrack(() => id));
  let share = $state<ShareFile | null>(null);
  let conflict = $state(false);
  let saving = $state(false);
  let ctx = $state<'ship' | 'combat' | 'quantum' | 'foot' | 'stale'>('ship');
  const sample = $derived.by(() => {
    if (ctx === 'combat') {
      const s = overlaySample('ship', 42, ['alert.missile_locked', 'alert.shields_low']);
      return {
        ...s,
        values: {
          ...s.values,
          'ship.hull': 0.22,
          'ship.shield': 0.24,
          'ship.shield.faces': [0.24, 0.88, 0.82, 0.46],
          'ship.fuel.quantum': 0.14,
        },
      };
    }
    if (ctx === 'stale') {
      const s = sampleValues('ship', 42);
      return { ...s, values: { ...s.values, 'game.link': { key: 'stale', on: false, pending: false, caution: false } } };
    }
    return sampleValues(ctx === 'quantum' ? 'quantum' : ctx === 'foot' ? 'foot' : 'ship', 42);
  });

  const failures = $derived(checkLook(look));
  const byToken = $derived(failuresByToken(failures));
  const figures = $derived(contrastFigures(look));
  const dirty = $derived(!readonly && (savedId === null ? canUndo(hist) : !sameJson(look, origin)));
  const DRAFT = 'This look';
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50 disabled:opacity-60';

  function set<G extends 'colour' | 'shape' | 'type' | 'effects' | 'frame' | 'variants'>(g: G, k: keyof Look[G], v: unknown, key: string | null = null) {
    if (readonly) return;
    hist = record(hist, setToken(look, g, k, v), key);
  }
  function setTop(patch: Partial<Look>, key: string | null = null) {
    if (readonly) return;
    hist = record(hist, { ...look, ...patch }, key);
  }
  /** The palette on, changed, or off again (the look then draws with its one accent). */
  function setPalette(patch: Partial<LookPalette> | null, key: string | null = null) {
    if (patch === null) return setTop({ palette: undefined }, key);
    const c = look.colour;
    const base: LookPalette = look.palette ?? { accents: [c.accent.slice(0, 7), c.heading.slice(0, 7) === c.accent.slice(0, 7) ? c.muted.slice(0, 7) : c.heading.slice(0, 7)], spread: 'panels', rows: 'off', keys: 'plain' };
    setTop({ palette: { ...base, ...patch } }, key);
  }
  const paletteIssues = $derived(failures.filter((f) => f.kind === 'palette').map(failureWords));
  const hexOk = (v: string) => /^#[0-9a-fA-F]{6}$/.test(v);

  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t?.closest('input, textarea, select')) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === 'z' && !e.shiftKey) {
      e.preventDefault();
      hist = undo(hist);
    } else if ((k === 'z' && e.shiftKey) || k === 'y') {
      e.preventDefault();
      hist = redo(hist);
    }
  }

  async function save(force = false) {
    if (readonly || failures.length) return;
    const before = origin;
    const target = savedId ?? freshId('look', lookIdsInUse(designer.data));
    const value = look;
    saving = true;
    try {
      await designer.change((l) => putLook(l, target, value), (fresh) => (savedId === null ? !fresh.looks[target] : sameJson(fresh.looks[target], before)), force);
      origin = designer.data.looks[target] ?? value;
      hist = { ...seal(hist), now: origin };
      savedId = target;
      conflict = false;
      toast('success', `Saved ${value.name}`, 'Every screen that uses it follows.');
    } catch (e) {
      if (e instanceof DesignerConflict) conflict = true;
      else toast('error', 'Not saved', toContractError(e).message);
    } finally {
      saving = false;
    }
  }

  $effect(() => {
    if (!dirty) {
      if (app.draft?.label === DRAFT) app.draft = null;
      return;
    }
    app.draft = { label: DRAFT, save: async () => (await save(), !dirty), discard: () => (hist = startHistory(origin)) };
  });
  onDestroy(() => {
    if (app.draft?.label === DRAFT) app.draft = null;
  });
  function close() {
    if (dirty) {
      app.pending = { kind: 'leave', what: 'close the look editor', proceed: onclose };
      return;
    }
    onclose();
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet issueList(list: string[] | undefined)}
  {#if list?.length}
    <ul class="text-destructive col-span-full grid gap-0.5 text-[11.5px]">
      {#each list as w (w)}<li class="flex items-start gap-1"><CircleAlert class="mt-0.5 size-3 shrink-0" aria-hidden="true" />{w}</li>{/each}
    </ul>
  {/if}
{/snippet}

{#snippet choose(id: string, label: string, value: string, options: readonly string[], onpick: (v: string) => void)}
  <div class="grid gap-1">
    <label for={id} class="text-[12px] font-medium">{label}</label>
    <select {id} class={sel} disabled={readonly} {value} onchange={(e) => onpick(e.currentTarget.value)}>
      {#each options as o (o)}<option value={o}>{o.replace(/_/g, ' ')}</option>{/each}
    </select>
  </div>
{/snippet}

{#snippet range(id: string, label: string, value: number, lo: number, hi: number, step: number, onpick: (v: number) => void, unit = 'px')}
  <div class="grid gap-1">
    <label for={id} class="flex justify-between text-[12px] font-medium"><span>{label}</span><span class="mono text-muted-foreground">{value}{unit}</span></label>
    <input {id} type="range" class="accent-primary h-6 w-full" min={lo} max={hi} {step} {value} disabled={readonly} oninput={(e) => onpick(Number(e.currentTarget.value))} onchange={() => (hist = seal(hist))} />
  </div>
{/snippet}

<div class="dz grid gap-3">
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="ghost" size="sm" onclick={close}><ArrowLeft aria-hidden="true" /> Looks</Button>
    <h2 class="min-w-[10rem] flex-1 truncate text-[16px] font-semibold">{look.name}{#if readonly}<span class="text-muted-foreground ml-2 text-[12px] font-normal">{from}, read-only</span>{:else if dirty}<span class="text-warning ml-2 text-[12px] font-normal">unsaved</span>{/if}</h2>
    {#if !readonly}
      <Button variant="ghost" size="sm" disabled={!canUndo(hist)} onclick={() => (hist = undo(hist))}><Undo2 aria-hidden="true" /> Undo</Button>
      <Button variant="ghost" size="sm" disabled={!canRedo(hist)} onclick={() => (hist = redo(hist))}><Redo2 aria-hidden="true" /> Redo</Button>
    {/if}
    <Button variant="outline" size="sm" onclick={() => onduplicate({ ...look, name: copyName(look.name, Object.values(designer.data.looks).map((l) => l.name)) })}><Copy aria-hidden="true" /> Duplicate</Button>
    <Button variant="outline" size="sm" onclick={() => (share = exportLook(look, app.overview?.app_version ?? ''))}><Share2 aria-hidden="true" /> Share</Button>
    {#if !readonly}
      <Button size="sm" disabled={!!failures.length || saving || (!dirty && savedId !== null)} aria-describedby="{uid}-why" onclick={() => void save()}><Save aria-hidden="true" /> Save</Button>
    {/if}
  </div>
  {#if !readonly && failures.length}
    <p id="{uid}-why" class="text-destructive text-[12.5px]" role="status">Save waits for {failures.length} {failures.length === 1 ? 'thing' : 'things'}: {failures.map(failureWords).join('; ')}.</p>
  {/if}

  <div class="grid items-start gap-3 lg:grid-cols-[minmax(320px,420px)_minmax(0,1fr)]">
    <!-- Tokens -->
    <div class="grid gap-3">
      <section class="dz-box grid gap-2 p-3" aria-labelledby="{uid}-g-name">
        <h3 id="{uid}-g-name" class="text-[13px] font-semibold">Name</h3>
        <label for="{uid}-name" class="sr-only">Name</label>
        <Input id="{uid}-name" value={look.name} maxlength={MAX_LOOK_NAME} disabled={readonly} oninput={(e) => setTop({ name: e.currentTarget.value.slice(0, MAX_LOOK_NAME) || 'Look' }, 'name')} />
      </section>

      <section class="dz-box grid gap-2 p-3" aria-labelledby="{uid}-g-col">
        <h3 id="{uid}-g-col" class="text-[13px] font-semibold">Colour</h3>
        {#each COLOUR_TOKENS as t (t)}
          <div class={cn('grid grid-cols-[1fr_auto_6.5rem] items-center gap-x-2 gap-y-1', byToken[t] && 'rounded-md ring-1 ring-destructive/50 px-1.5 py-1')}>
            <label for="{uid}-c-{t}" class="text-[12.5px]">{TOKEN_WORDS[t]} <span class="mono text-muted-foreground text-[10.5px]">{t}</span></label>
            <input
              id="{uid}-c-{t}"
              type="color"
              class="h-8 w-10 cursor-pointer rounded border bg-transparent p-0.5 disabled:cursor-default"
              disabled={readonly}
              value={look.colour[t].slice(0, 7)}
              oninput={(e) => set('colour', t, SEE_THROUGH.includes(t) ? withAlpha(e.currentTarget.value, alphaOf(look.colour[t])) : e.currentTarget.value, `c-${t}`)}
            />
            <Input
              aria-label="{TOKEN_WORDS[t]} as hex"
              class="mono h-8 text-[12px]"
              disabled={readonly}
              value={look.colour[t].slice(0, 7)}
              onchange={(e) => {
                const v = e.currentTarget.value.trim();
                if (hexOk(v)) set('colour', t, SEE_THROUGH.includes(t) ? withAlpha(v, alphaOf(look.colour[t])) : v.toLowerCase());
                else e.currentTarget.value = look.colour[t].slice(0, 7);
              }}
            />
            {#if SEE_THROUGH.includes(t)}
              <div class="col-span-full">
                {@render range(`${uid}-a-${t}`, `${TOKEN_WORDS[t]} opacity`, Math.round(alphaOf(look.colour[t]) * 100), 0, 100, 1, (v) => set('colour', t, withAlpha(look.colour[t], v / 100), `a-${t}`), ' %')}
              </div>
            {/if}
            {@render issueList(byToken[t])}
          </div>
        {/each}
        <label class="flex items-start gap-2 text-[12.5px]">
          <input type="checkbox" class="mt-0.5 size-4" disabled={readonly} checked={look.floor === 'on'} onchange={(e) => setTop({ floor: e.currentTarget.checked ? 'on' : 'off' })} />
          <span>Keep a 60 % surface under see-through panels (over a game or a stream the background is unknown). Off only if you know what is behind it.</span>
        </label>
      </section>

      <section class="dz-box grid grid-cols-2 gap-2 p-3" aria-labelledby="{uid}-g-pal">
        <h3 id="{uid}-g-pal" class="col-span-full text-[13px] font-semibold">Several accents</h3>
        <label class="col-span-full flex items-start gap-2 text-[12.5px]">
          <input type="checkbox" class="mt-0.5 size-4" disabled={readonly} checked={!!look.palette} onchange={(e) => setPalette(e.currentTarget.checked ? {} : null)} />
          <span>Panels take turns in {MIN_ACCENTS} to {MAX_ACCENTS} accents, keys by what they do. Off: the one accent above.</span>
        </label>
        {#if look.palette}
          {@const p = look.palette}
          <div class="col-span-full flex flex-wrap items-center gap-2" role="group" aria-label="Accents">
            {#each p.accents as c, i (i)}
              <span class="flex items-center gap-0.5">
                <input type="color" class="h-8 w-10 cursor-pointer rounded border bg-transparent p-0.5" aria-label="Accent {i + 1}" disabled={readonly} value={c} oninput={(e) => setPalette({ accents: p.accents.map((x, j) => (j === i ? e.currentTarget.value : x)) }, `pal-${i}`)} />
                <Button size="icon-sm" variant="ghost" aria-label="Remove accent {i + 1}" disabled={readonly || p.accents.length <= MIN_ACCENTS} onclick={() => setPalette({ accents: p.accents.filter((_, j) => j !== i) })}><X aria-hidden="true" /></Button>
              </span>
            {/each}
            <Button size="sm" variant="ghost" disabled={readonly || p.accents.length >= MAX_ACCENTS} onclick={() => setPalette({ accents: [...p.accents, look.colour.text.slice(0, 7)] })}><Plus aria-hidden="true" /> Accent</Button>
          </div>
          {@render choose(`${uid}-p-s`, 'Take turns by', p.spread, SPREADS, (v) => setPalette({ spread: v as LookPalette['spread'] }))}
          {@render choose(`${uid}-p-k`, 'Keys at rest', p.keys, KEY_FACES, (v) => setPalette({ keys: v as LookPalette['keys'] }))}
          <label class="col-span-full flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" disabled={readonly} checked={p.rows === 'on'} onchange={(e) => setPalette({ rows: e.currentTarget.checked ? 'on' : 'off' })} /> A coloured block beside each figure</label>
          {@render issueList(paletteIssues)}
        {/if}
      </section>

      <section class="dz-box grid grid-cols-2 gap-2 p-3" aria-labelledby="{uid}-g-shape">
        <h3 id="{uid}-g-shape" class="col-span-full text-[13px] font-semibold">Shape</h3>
        <div class="col-span-full">{@render choose(`${uid}-corner`, 'Corners', look.shape.corner, CORNERS, (v) => set('shape', 'corner', v))}</div>
        {@render range(`${uid}-radius`, 'Radius', look.shape.radius, RANGES.radius[0], RANGES.radius[1], 1, (v) => set('shape', 'radius', v, 'radius'))}
        {@render range(`${uid}-edge`, 'Edge width', look.shape.edge_width, RANGES.edge_width[0], RANGES.edge_width[1], 1, (v) => set('shape', 'edge_width', v, 'edge'))}
        {@render range(`${uid}-pad`, 'Padding', look.shape.pad, RANGES.pad[0], RANGES.pad[1], 1, (v) => set('shape', 'pad', v, 'pad'))}
        {@render range(`${uid}-gap`, 'Gap', look.shape.gap, RANGES.gap[0], RANGES.gap[1], 1, (v) => set('shape', 'gap', v, 'gap'))}
      </section>

      <section class="dz-box grid grid-cols-2 gap-2 p-3" aria-labelledby="{uid}-g-type">
        <h3 id="{uid}-g-type" class="col-span-full text-[13px] font-semibold">Type</h3>
        <div class="col-span-full">{@render choose(`${uid}-face`, 'Face (bundled with the app)', look.type.face, FACES, (v) => set('type', 'face', v))}</div>
        {@render range(`${uid}-ls`, 'Label size', look.type.label_size, RANGES.label_size[0], RANGES.label_size[1], 1, (v) => set('type', 'label_size', v, 'ls'))}
        {@render range(`${uid}-vs`, 'Value size', look.type.value_size, RANGES.value_size[0], RANGES.value_size[1], 1, (v) => set('type', 'value_size', v, 'vs'))}
        <label class="col-span-full flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" disabled={readonly} checked={look.type.caps} onchange={(e) => set('type', 'caps', e.currentTarget.checked)} /> Capitals for labels and titles</label>
      </section>

      <section class="dz-box grid grid-cols-2 gap-2 p-3" aria-labelledby="{uid}-g-fx">
        <h3 id="{uid}-g-fx" class="col-span-full text-[13px] font-semibold">Effects <span class="text-muted-foreground text-[11.5px] font-normal">off under reduced motion, in the overlay's performance mode and on a paired device</span></h3>
        {@render range(`${uid}-glow`, 'Glow', Math.round(look.effects.glow * 100), 0, 100, 5, (v) => set('effects', 'glow', v / 100, 'glow'), ' %')}
        {@render choose(`${uid}-glowon`, 'Glow on', look.effects.glow_on, GLOW_ON, (v) => set('effects', 'glow_on', v))}
        {@render range(`${uid}-scan`, 'Scan lines', Math.round(look.effects.scan * 100), 0, 100, 5, (v) => set('effects', 'scan', v / 100, 'scan'), ' %')}
        {@render choose(`${uid}-bd`, 'Backdrop', look.effects.backdrop, BACKDROPS, (v) => set('effects', 'backdrop', v))}
        {@render choose(`${uid}-mo`, 'Motion', look.effects.motion, MOTIONS, (v) => set('effects', 'motion', v))}
      </section>

      <section class="dz-box grid grid-cols-2 gap-2 p-3" aria-labelledby="{uid}-g-frame">
        <h3 id="{uid}-g-frame" class="col-span-full text-[13px] font-semibold">Frame</h3>
        {@render choose(`${uid}-fr`, 'Frame', look.frame.frame, FRAMES, (v) => set('frame', 'frame', v))}
        {@render choose(`${uid}-ta`, 'Title', look.frame.title_at, TITLE_AT, (v) => set('frame', 'title_at', v))}
        {@render choose(`${uid}-rail`, 'Rail', look.frame.rail, RAILS, (v) => set('frame', 'rail', v))}
        {#if look.frame.rail !== 'off'}{@render range(`${uid}-rs`, 'Rail width', look.frame.rail_size ?? 10, RANGES.rail_size[0], RANGES.rail_size[1], 1, (v) => set('frame', 'rail_size', v, 'rs'))}{/if}
        {@render choose(`${uid}-rm`, 'Rail marks', look.frame.rail_marks, OFF_ON, (v) => set('frame', 'rail_marks', v))}
        {@render choose(`${uid}-fm`, 'Frame marks', look.frame.frame_marks, FRAME_MARKS, (v) => set('frame', 'frame_marks', v))}
        {@render choose(`${uid}-ed`, 'Double edge', look.frame.edge_double, OFF_ON, (v) => set('frame', 'edge_double', v))}
        <fieldset class="col-span-full grid gap-1.5">
          <legend class="mb-1 text-[12px] font-medium">Rail colours ({look.frame.rail_colors.length} of {MAX_RAIL_COLORS}) <span class="text-muted-foreground font-normal">decoration only</span></legend>
          <div class="flex flex-wrap items-center gap-1.5">
            {#each look.frame.rail_colors as c, i (i)}
              <span class="flex items-center gap-0.5">
                <input type="color" aria-label="Rail colour {i + 1}" class="h-8 w-10 rounded border bg-transparent p-0.5" disabled={readonly} value={c} oninput={(e) => set('frame', 'rail_colors', look.frame.rail_colors.map((x, k) => (k === i ? e.currentTarget.value : x)), `rail-${i}`)} />
                <Button size="icon-sm" variant="ghost" aria-label="Remove rail colour {i + 1}" disabled={readonly} onclick={() => set('frame', 'rail_colors', look.frame.rail_colors.filter((_, k) => k !== i))}><X aria-hidden="true" /></Button>
              </span>
            {/each}
            <Button size="sm" variant="ghost" disabled={readonly || look.frame.rail_colors.length >= MAX_RAIL_COLORS} onclick={() => set('frame', 'rail_colors', [...look.frame.rail_colors, look.colour.accent.slice(0, 7)])}><Plus aria-hidden="true" /> Colour</Button>
          </div>
        </fieldset>
      </section>

      <section class="dz-box grid grid-cols-2 gap-2 p-3" aria-labelledby="{uid}-g-var">
        <h3 id="{uid}-g-var" class="col-span-full text-[13px] font-semibold">Variants</h3>
        {#each Object.keys(VARIANTS) as k (k)}
          {@render choose(`${uid}-v-${k}`, k[0]!.toUpperCase() + k.slice(1), look.variants[k as keyof typeof VARIANTS] ?? 'classic', VARIANTS[k as keyof typeof VARIANTS], (v) => set('variants', k as keyof typeof VARIANTS, v))}
        {/each}
      </section>
    </div>

    <!-- Preview and figures -->
    <div class="grid gap-3 lg:sticky lg:top-0">
      <section class="dz-box grid gap-2 p-3" aria-labelledby="{uid}-pv">
        <div class="flex flex-wrap items-center gap-2">
          <h3 id="{uid}-pv" class="flex-1 text-[13px] font-semibold">Preview</h3>
          <label for="{uid}-ctx" class="text-muted-foreground text-[12px]">Sample</label>
          <select id="{uid}-ctx" class="border-input bg-background h-8 rounded-md border px-2 text-[12.5px]" bind:value={ctx}>
            <option value="ship">Cruise (in a ship)</option>
            <option value="combat">Combat (warnings &amp; low)</option>
            <option value="quantum">Quantum travel</option>
            <option value="foot">On foot (no ship)</option>
            <option value="stale">Stale link</option>
          </select>
        </div>
        <LookPreview {look} {sample} height={820} />
      </section>
      <section class="dz-box grid gap-1.5 p-3" aria-labelledby="{uid}-fig">
        <h3 id="{uid}-fig" class="text-[13px] font-semibold">Contrast <span class="text-muted-foreground text-[11.5px] font-normal">4.5:1 for text; tones 3:1 when values are 24 px and up</span></h3>
        <ul class="grid gap-1 sm:grid-cols-2">
          {#each figures as f (`${f.fg}/${f.bg}`)}
            <li class="flex items-center gap-1.5 text-[12.5px]">
              {#if f.ok}<CircleCheck class="text-success size-3.5 shrink-0" aria-label="Passes" />{:else}<CircleAlert class="text-destructive size-3.5 shrink-0" aria-label="Fails" />{/if}
              <span class="min-w-0 flex-1 truncate">{TOKEN_WORDS[f.fg]} on {TOKEN_WORDS[f.bg].toLowerCase()}</span>
              <span class={cn('mono text-[12px]', !f.ok && 'text-destructive')}>{f.ratio}:1</span>
            </li>
          {/each}
        </ul>
        {#each failures.filter((f) => f.kind !== 'contrast') as f, i (i)}
          <p class="text-destructive flex items-start gap-1 text-[12.5px]"><CircleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {failureWords(f)}</p>
        {/each}
      </section>
    </div>
  </div>
</div>

<ShareDialog bind:file={share} what="this look" />

<Dialog.Root bind:open={conflict}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>Changed in another window</Dialog.Title>
      <Dialog.Description>This look was saved in another window since you opened it. Write yours over it, or keep theirs.</Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => ((conflict = false), savedId && designer.data.looks[savedId] && ((origin = designer.data.looks[savedId]!), (hist = startHistory(origin))))}>Keep theirs</Button>
      <Button onclick={() => void save(true)}>Write mine over it</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
