<script lang="ts">
  /**
   * The inspector's fields for the instruments and controls (docs/plans/specs/v2-panel-designer.md,
   * step U7): lists of levels, lines, phases, messages, states and choices, each entry with its own
   * signal, action, words and rule. Every edit is a patch of the element; the parser checks it all
   * again on save.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import ActionPicker from './ActionPicker.svelte';
  import RuleBuilder from './RuleBuilder.svelte';
  import SignalPicker from './SignalPicker.svelte';
  import WheelMenuFields from './WheelMenuFields.svelte';
  import TonesEditor from './TonesEditor.svelte';
  import { DANGEROUS_ACTIONS, FORMATS, ICONS, KEY_LOOKS, LEVEL_STYLES, LOG_LISTS, MAX_BANNERS, MAX_BANNER_TEXT, MAX_CHART_LINES, MAX_CHOICES, MAX_LABEL, MAX_SLICES, MIN_SLICES, MAX_LEVELS, MAX_MARKS, MAX_NAME, MAX_SHIP_MARKS, MAX_STATES, MAX_STEPS, MAX_UNIT, PAGES_GOES, PAGE_GOES, PROGRESS_STYLES, TONES, accepts, type ControlEl, type Element, type Enabled, type LogbookEl, type Mark, type SignalUse } from '@/lib/designer/panel';
  import { defOf } from '@/lib/designer/pluginValues';
  import { LOG_LIST_LABEL } from '@/lib/designer/editor';
  import { signalWords } from '@/lib/designer/catalog';
  import { partNeeds } from '@/lib/stores/partNeeds.svelte';
  import { SWITCH_ABOUT, SWITCH_IDS, SWITCH_LABEL } from '@/lib/designer/appSwitch';
  import type { Rule } from '@/lib/designer/rules';
  import { humanName } from '@/lib/telemetry';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  type Inst = Extract<Element, { kind: 'levels' | 'dial' | 'steps' | 'progress' | 'chart' | 'banner' | 'clock' | 'ship' }> | ControlEl | LogbookEl;
  let { el, values, onpatch, readonly = false }: { el: Inst; values: TelemetrySignals | null; onpatch: (patch: Record<string, unknown>, key?: string) => void; readonly?: boolean } = $props();

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50 disabled:opacity-60';
  const TONE_WORDS: Record<string, string> = { ok: 'OK', warn: 'Caution', danger: 'Warning', dim: 'Quiet' };
  const LOOK_WORDS: Record<string, string> = { on: 'Lit', off: 'Quiet', moving: 'On its way' };
  type AnyItem = Record<string, unknown>;

  let sigFor = $state.raw<{ use: SignalUse; current: string | null; set: (id: string) => void } | null>(null);
  let actFor = $state.raw<{ current: string; set: (a: string) => void } | null>(null);

  const txt = (v: string, max: number) => (v.trim() === '' ? undefined : v.slice(0, max));
  const num = (v: string) => (v.trim() !== '' && Number.isFinite(Number(v)) ? Number(v) : undefined);
  const clean = (o: AnyItem) => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined));
  function put(key: string, list: readonly object[], i: number, patch: AnyItem | null) {
    const next = patch === null ? list.filter((_, k) => k !== i) : list.map((x, k) => (k === i ? clean({ ...x, ...patch }) : x));
    onpatch({ [key]: next.length ? next : undefined }, patch && Object.keys(patch).length === 1 ? `${key}.${i}.${Object.keys(patch)[0]}` : undefined);
  }
  const add = (key: string, list: readonly object[], item: object) => onpatch({ [key]: [...list, item] });
  function up(key: string, list: readonly object[], i: number) {
    const next = [...list];
    [next[i - 1], next[i]] = [next[i]!, next[i - 1]!];
    onpatch({ [key]: next });
  }
  const lit: Rule = { signal: 'game.in_ship', is: true };
</script>

{#snippet label(id: string, words: string, hint = '')}
  <label for={id} class="text-[12px] font-medium">{words}{#if hint}<span class="text-muted-foreground font-normal"> · {hint}</span>{/if}</label>
{/snippet}
{#snippet words(id: string, name: string, value: string | undefined, max: number, set: (v: string | undefined) => void)}
  <div class="grid min-w-0 gap-1">{@render label(id, name)}<Input {id} value={value ?? ''} maxlength={max} disabled={readonly} oninput={(e) => set(txt(e.currentTarget.value, max))} /></div>
{/snippet}
{#snippet number(id: string, name: string, value: number | undefined, set: (v: number | undefined) => void)}
  <div class="grid min-w-0 gap-1">{@render label(id, name)}<Input {id} type="number" value={value ?? ''} disabled={readonly} onchange={(e) => set(num(e.currentTarget.value))} /></div>
{/snippet}
{#snippet choose(id: string, name: string, value: string | undefined, options: readonly string[], set: (v: string | undefined) => void, say: Record<string, string> = {}, none = 'Default')}
  <div class="grid min-w-0 gap-1">{@render label(id, name)}
    <select {id} class={sel} disabled={readonly} value={value ?? ''} onchange={(e) => set(e.currentTarget.value || undefined)}>
      <option value="">{none}</option>
      {#each options as o (o)}<option value={o}>{say[o] ?? o[0]!.toUpperCase() + o.slice(1).replace(/-/g, ' ')}</option>{/each}
    </select>
  </div>
{/snippet}
{#snippet tick(name: string, value: boolean, set: (v: boolean) => void)}
  <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" checked={value} disabled={readonly} onchange={(e) => set(e.currentTarget.checked)} /> {name}</label>
{/snippet}
{#snippet signal(name: string, value: string | undefined, use: SignalUse, set: (id: string | undefined) => void, optional = false)}
  <div class="grid gap-1">
    <span class="text-[12px] font-medium">{name}</span>
    <div class="flex items-center gap-1">
      <Button variant="outline" size="sm" class="min-w-0 flex-1 justify-start" disabled={readonly} aria-label="{name}: {value ? signalWords(value) : 'none'}" onclick={() => (sigFor = { use, current: value ?? null, set })}><span class="truncate">{value ? signalWords(value) : 'Pick a signal…'}</span></Button>
      {#if optional && value}<Button size="icon-sm" variant="ghost" aria-label="Clear {name}" disabled={readonly} onclick={() => set(undefined)}><X aria-hidden="true" /></Button>{/if}
    </div>
  </div>
{/snippet}
{#snippet action(name: string, value: string | undefined, set: (a: string | undefined) => void, optional = false)}
  <div class="grid gap-1">
    <span class="text-[12px] font-medium">{name}</span>
    <div class="flex items-center gap-1">
      <Button variant="outline" size="sm" class="min-w-0 flex-1 justify-start" disabled={readonly} aria-label="{name}: {value ? humanName(value) : 'none'}" onclick={() => (actFor = { current: value ?? '', set })}><span class="truncate">{value ? humanName(value) : optional ? "The button's own action" : 'Pick an action…'}</span></Button>
      {#if optional && value}<Button size="icon-sm" variant="ghost" aria-label="Use the button's own action" disabled={readonly} onclick={() => set(undefined)}><X aria-hidden="true" /></Button>{/if}
    </div>
    {#if value && DANGEROUS_ACTIONS.includes(value)}<p class="text-destructive text-[12px]">Dangerous: it asks every time.</p>{/if}
  </div>
{/snippet}
{#snippet head(key: string, list: readonly object[], i: number, name: string)}
  <div class="flex items-center gap-1">
    <span class="min-w-0 flex-1 truncate text-[12.5px] font-semibold">{name}</span>
    {#if i > 0}<Button size="icon-sm" variant="ghost" aria-label="Move {name} up" disabled={readonly} onclick={() => up(key, list, i)}><ArrowUp aria-hidden="true" /></Button>{/if}
    <Button size="icon-sm" variant="ghost" aria-label="Remove {name}" disabled={readonly} onclick={() => put(key, list, i, null)}><X aria-hidden="true" /></Button>
  </div>
{/snippet}
{#snippet more(key: string, list: readonly object[], max: number, name: string, item: object)}
  <Button size="sm" variant="outline" disabled={readonly || list.length >= max} onclick={() => add(key, list, item)}><Plus aria-hidden="true" /> {name}{list.length >= max ? ` (${max} at most)` : ''}</Button>
{/snippet}
{#snippet limits(key: string, list: readonly Mark[])}
  <fieldset class="grid gap-1.5">
    <legend class="mb-1 text-[12px] font-medium">Limits drawn on it</legend>
    {#each list as m, i (i)}
      <div class="flex items-end gap-1.5">
        {@render number(`${uid}-${key}-${i}`, 'At', m.at, (v) => v !== undefined && put(key, list, i, { at: v }))}
        {@render choose(`${uid}-${key}-t-${i}`, 'Tone', m.tone, TONES, (v) => put(key, list, i, { tone: v }), TONE_WORDS, 'None')}
        <Button size="icon-sm" variant="ghost" aria-label="Remove limit {i + 1}" disabled={readonly} onclick={() => put(key, list, i, null)}><X aria-hidden="true" /></Button>
      </div>
    {/each}
    {@render more(key, list, MAX_MARKS, 'Limit', { at: 0, tone: 'warn' })}
  </fieldset>
{/snippet}
{#snippet pressable(e: Enabled | undefined)}
  <fieldset class="grid gap-1.5">
    <legend class="mb-1 text-[12px] font-medium">Can be pressed when</legend>
    <RuleBuilder label="Can be pressed when" none="Always" empty="Whenever the game takes it." rule={e?.when} {values} onchange={(r: Rule | undefined) => onpatch({ enabled: r ? clean({ when: r, reason: e?.reason }) : undefined })} />
    {#if e}{@render words(`${uid}-reason`, 'Words shown when it cannot', e.reason, MAX_BANNER_TEXT, (v) => onpatch({ enabled: clean({ when: e.when, reason: v }) }, 'enabled.reason'))}{/if}
  </fieldset>
{/snippet}

{#if el.kind === 'levels' || el.kind === 'chart'}
  {@const max = el.kind === 'levels' ? MAX_LEVELS : MAX_CHART_LINES}
  {@const use = el.kind === 'levels' ? 'level_item' : 'chart_item'}
  {#if el.kind === 'levels'}{@render choose(`${uid}-style`, 'Drawn as', el.style, LEVEL_STYLES, (v) => onpatch({ style: v }), { nested: 'Rings inside each other', row: 'Rings side by side', columns: 'Upright bars' })}
    <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" disabled={readonly} checked={!!el.hit} onchange={(e) => onpatch({ hit: e.currentTarget.checked || undefined })} /> Flash on a hit (hull and shields)</label>
  {/if}
  {#each el.items as it, i (i)}
    <div class="grid gap-1.5 rounded-md border p-2">
      {@render head('items', el.items, i, it.label ?? signalWords(it.signal))}
      {@render signal('Signal', it.signal, use, (id) => id && put('items', el.items, i, { signal: id }))}
      {@render words(`${uid}-l-${i}`, 'Name', it.label, MAX_LABEL, (v) => put('items', el.items, i, { label: v }))}
      {#if el.kind === 'levels' && 'tones' in it}<TonesEditor tones={it.tones} def={defOf(it.signal)} onchange={(t) => put('items', el.items, i, { tones: t })} />{:else if el.kind === 'levels'}<Button size="sm" variant="ghost" disabled={readonly} onclick={() => put('items', el.items, i, { tones: [{ below: 0.3, tone: 'warn' }] })}>Add a tone</Button>{/if}
    </div>
  {/each}
  {@render more('items', el.items, max, el.kind === 'levels' ? 'Level' : 'Line', { signal: el.kind === 'levels' ? 'ship.boost' : 'ship.g' })}
  {#if el.kind === 'chart'}
    <p class="text-muted-foreground text-[11.5px]">Lines share one scale, so all need the same unit.</p>
    {@render number(`${uid}-win`, 'Seconds shown (30 to 3600)', el.window_s, (v) => onpatch({ window_s: v === undefined ? undefined : Math.max(30, Math.min(3600, Math.round(v))) }))}
    {@render tick('Fill under the first line', el.area ?? false, (v) => onpatch({ area: v || undefined }))}
    {@render limits('limits', el.limits ?? [])}
  {/if}
{:else if el.kind === 'dial'}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  <div class="grid grid-cols-2 gap-2">
    {@render number(`${uid}-min`, 'Scale from', el.min, (v) => onpatch({ min: v }))}
    {@render number(`${uid}-max`, 'Scale to', el.max, (v) => onpatch({ max: v }))}
    {@render words(`${uid}-unit`, 'Unit', el.unit, MAX_UNIT, (v) => onpatch({ unit: v }, 'unit'))}
    {@render choose(`${uid}-format`, 'Format', el.format, FORMATS, (v) => onpatch({ format: v }))}
  </div>
  {@render signal('Peak (a second pointer)', el.peak, 'dial_peak', (id) => onpatch({ peak: id }), true)}
  {@render limits('marks', el.marks ?? [])}
  <fieldset class="grid gap-1"><legend class="mb-1 text-[12px] font-medium">Tones (they colour the scale too)</legend><TonesEditor tones={el.tones} def={defOf(el.signal)} onchange={(t) => onpatch({ tones: t })} /></fieldset>
{:else if el.kind === 'progress'}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  {@render choose(`${uid}-style`, 'Drawn as', el.style, PROGRESS_STYLES, (v) => onpatch({ style: v }))}
  <div class="grid grid-cols-2 gap-2">
    {@render number(`${uid}-goal`, 'Goal (a number)', el.goal, (v) => onpatch({ goal: v && v > 0 ? v : undefined }))}
    {@render signal('or from a signal', el.goal_signal, 'progress_goal', (id) => onpatch({ goal_signal: id }), true)}
  </div>
  {@render signal('Time left', el.time, 'progress_time', (id) => onpatch({ time: id }), true)}
  {@render words(`${uid}-done`, 'Words when done', el.done_text, MAX_LABEL, (v) => onpatch({ done_text: v }, 'done'))}
{:else if el.kind === 'steps'}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  {@render tick('Fill the ones before it (they follow each other)', el.trail ?? false, (v) => onpatch({ trail: v || undefined }))}
  <p class="text-muted-foreground text-[11.5px]">The first whose rule holds is lit.</p>
  {#each el.steps as s, i (i)}
    <div class="grid gap-1.5 rounded-md border p-2">
      {@render head('steps', el.steps, i, `${i + 1}. ${s.label}`)}
      <div class="grid grid-cols-2 gap-2">
        {@render words(`${uid}-s-${i}`, 'Words', s.label, MAX_LABEL, (v) => put('steps', el.steps, i, { label: v ?? ' ' }))}
        {@render choose(`${uid}-st-${i}`, 'Tone', s.tone, TONES, (v) => put('steps', el.steps, i, { tone: v }), TONE_WORDS, 'None')}
      </div>
      <RuleBuilder label="Lit when" none={null} rule={s.when} {values} onchange={(r: Rule | undefined) => put('steps', el.steps, i, { when: r ?? lit })} />
    </div>
  {/each}
  {@render more('steps', el.steps, MAX_STEPS, 'Phase', { label: 'Phase', when: lit })}
{:else if el.kind === 'banner'}
  <p class="text-muted-foreground text-[11.5px]">The first whose rule holds shows, large. Put the worst first.</p>
  {#each el.items as b, i (i)}
    <div class="grid gap-1.5 rounded-md border p-2">
      {@render head('items', el.items, i, b.text)}
      {@render words(`${uid}-b-${i}`, 'Message', b.text, MAX_BANNER_TEXT, (v) => put('items', el.items, i, { text: v ?? ' ' }))}
      <div class="grid grid-cols-2 gap-2">
        {@render words(`${uid}-bn-${i}`, 'Smaller line', b.note, MAX_BANNER_TEXT, (v) => put('items', el.items, i, { note: v }))}
        {@render choose(`${uid}-bt-${i}`, 'Tone', b.tone, TONES, (v) => put('items', el.items, i, { tone: v }), TONE_WORDS)}
      </div>
      <RuleBuilder label="Shown when" none={null} rule={b.when} {values} onchange={(r: Rule | undefined) => put('items', el.items, i, { when: r ?? lit })} />
    </div>
  {/each}
  {@render more('items', el.items, MAX_BANNERS, 'Message', { when: { signal: 'alert.hull_critical', is: true }, text: 'Hull critical', tone: 'danger' })}
  {@render words(`${uid}-calm`, 'Words when none holds', el.calm, MAX_BANNER_TEXT, (v) => onpatch({ calm: v }, 'calm'))}
{:else if el.kind === 'clock'}
  {@render choose(`${uid}-zone`, 'Shows', el.zone, ['local', 'utc', 'session'], (v) => onpatch({ zone: v }), { local: "This PC's time", utc: 'UTC', session: 'How long this session has run' }, "This PC's time")}
  {@render tick('Seconds too', el.seconds ?? false, (v) => onpatch({ seconds: v || undefined }))}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
{:else if el.kind === 'ship'}
  {@render signal('Hull (the ship\u2019s fill)', el.hull, 'ship_hull', (id) => onpatch({ hull: id }), true)}
  {#each el.marks ?? [] as m, i (i)}
    <div class="grid gap-1.5 rounded-md border p-2">
      {@render head('marks', el.marks ?? [], i, m.label ?? signalWords(m.signal))}
      {@render signal('Warning', m.signal, 'lamp_item', (id) => id && put('marks', el.marks ?? [], i, { signal: id }))}
      <div class="grid grid-cols-2 gap-2">
        {@render words(`${uid}-m-${i}`, 'Name', m.label, MAX_LABEL, (v) => put('marks', el.marks ?? [], i, { label: v }))}
        {@render choose(`${uid}-mi-${i}`, 'Icon', m.icon, ICONS, (v) => put('marks', el.marks ?? [], i, { icon: v }), {}, 'None')}
      </div>
    </div>
  {/each}
  {@render more('marks', el.marks ?? [], MAX_SHIP_MARKS, 'Warning', { signal: 'ship.lamp.prox', label: 'Proximity' })}
{:else if el.kind === 'button'}
  <fieldset class="grid gap-1.5">
    <legend class="mb-1 text-[12px] font-medium">States ({el.states?.length ?? 0} of {MAX_STATES})</legend>
    <p class="text-muted-foreground text-[11.5px]">The first whose rule holds is what the button shows and what one press sends. With none, it shows its label and sends its own action.</p>
    {#each el.states ?? [] as s, i (i)}
      <div class="grid gap-1.5 rounded-md border p-2">
        {@render head('states', el.states ?? [], i, `${i + 1}. ${s.label}`)}
        <div class="grid grid-cols-2 gap-2">
          {@render words(`${uid}-sl-${i}`, 'State in words', s.label, MAX_LABEL, (v) => put('states', el.states ?? [], i, { label: v ?? ' ' }))}
          {@render choose(`${uid}-sk-${i}`, 'Looks', s.look, KEY_LOOKS, (v) => put('states', el.states ?? [], i, { look: v }), LOOK_WORDS, 'Quiet')}
          {@render choose(`${uid}-si-${i}`, 'Icon', s.icon, ICONS, (v) => put('states', el.states ?? [], i, { icon: v }), {}, "The button's")}
          {@render choose(`${uid}-sn-${i}`, 'Tone', s.tone, TONES, (v) => put('states', el.states ?? [], i, { tone: v }), TONE_WORDS, 'None')}
        </div>
        {@render action('A press sends', s.action, (a) => put('states', el.states ?? [], i, { action: a }), true)}
        <RuleBuilder label="In this state when" none={null} rule={s.when} {values} onchange={(r: Rule | undefined) => put('states', el.states ?? [], i, { when: r ?? lit })} />
      </div>
    {/each}
    {@render more('states', el.states ?? [], MAX_STATES, 'State', { when: { signal: el.state ?? 'control.gear', is: 'DOWN' }, label: 'DOWN', look: 'on' })}
  </fieldset>
  {@render pressable(el.enabled)}
{:else if el.kind === 'toggle'}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  {@render action('Turns it on', el.on, (a) => a && onpatch({ on: a }))}
  {@render action('Turns it off', el.off, (a) => a && onpatch({ off: a }))}
  <fieldset class="grid gap-1"><legend class="mb-1 text-[12px] font-medium">It is on when</legend><RuleBuilder label="It is on when" none={null} rule={el.when} {values} onchange={(r: Rule | undefined) => onpatch({ when: r ?? lit })} /></fieldset>
  {@render pressable(el.enabled)}
{:else if el.kind === 'selector' || el.kind === 'wheel'}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  {#each el.items as c, i (i)}
    <div class="grid gap-1.5 rounded-md border p-2">
      {@render head('items', el.items, i, `${i + 1}. ${c.label}`)}
      <div class="grid grid-cols-2 gap-2">
        {@render words(`${uid}-c-${i}`, 'Words', c.label, MAX_LABEL, (v) => put('items', el.items, i, { label: v ?? ' ' }))}
        {@render choose(`${uid}-ci-${i}`, 'Icon', c.icon, ICONS, (v) => put('items', el.items, i, { icon: v }), {}, "The action's")}
      </div>
      {@render action('A press sends', c.action, (a) => a && put('items', el.items, i, { action: a }))}
      <RuleBuilder label="In force when" none="Never lit" empty="Never lit." rule={c.when} {values} onchange={(r: Rule | undefined) => put('items', el.items, i, { when: r })} />
    </div>
  {/each}
  {#if el.kind === 'wheel'}
    {@render more('items', el.items, MAX_SLICES, 'Slice', { label: 'Wave', action: 'emote_wave' })}
    <p class="text-muted-foreground text-[11.5px]">The first slice is at the top, the rest go round clockwise. A wheel needs at least {MIN_SLICES}.</p>
  {:else}
    {@render more('items', el.items, MAX_CHOICES, 'Choice', { label: 'Flight', action: 'v_set_flight_mode', when: { signal: 'control.operator_mode', is: 'FLIGHT' } })}
  {/if}
  {@render pressable(el.enabled)}
{:else if el.kind === 'wheel_menu'}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  <WheelMenuFields {el} {values} {onpatch} {readonly} {words} {choose} {action} />
  {@render pressable(el.enabled)}
{:else if el.kind === 'stepper'}
  {@render words(`${uid}-label`, 'Name', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  {@render action('Minus sends', el.minus, (a) => a && onpatch({ minus: a }))}
  {@render action('Plus sends', el.plus, (a) => a && onpatch({ plus: a }))}
  {@render signal('Value between them', el.signal, 'readout', (id) => onpatch({ signal: id }), true)}
  {@render pressable(el.enabled)}
{:else if el.kind === 'page' || el.kind === 'pages'}
  {@render choose(`${uid}-go`, 'Goes to', el.go, [...PAGE_GOES, ...PAGES_GOES], (v) => onpatch({ kind: PAGES_GOES.some((x) => x === v) ? 'pages' : 'page', go: v ?? 'next', page: v === 'named' ? ((el.kind === 'page' && el.page) || 'Main') : undefined }), { next: 'The next page', previous: 'The previous page', follow: 'Following again', named: 'A page by its name', overview: 'All pages, to pick one', back: 'Back to the page above' }, 'The next page')}
  {#if el.go === 'named'}{@render words(`${uid}-page`, 'Page name', el.page, MAX_NAME, (v) => onpatch({ page: v ?? ' ' }, 'page'))}{/if}
  {@render words(`${uid}-label`, 'Label', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  {@render choose(`${uid}-icon`, 'Icon', el.icon, ICONS, (v) => onpatch({ icon: v }), {}, 'Default')}
  <p class="text-muted-foreground text-[11.5px]">Moves between the pages of the design it is on. Nothing goes to the game.</p>
{:else if el.kind === 'emotes'}
  <p class="text-muted-foreground text-[11.5px]">Every emote the game lists, as keys. As many as fit are shown at once; Previous and Next turn the page. One press sends one emote. The list comes from the game once you have spawned, with "Allow game actions" on. A stream and the game overlay leave it out.</p>
{:else if el.kind === 'logbook'}
  {@render choose(`${uid}-of`, 'Lists', el.of, LOG_LISTS, (v) => onpatch({ of: v ?? 'steps' }), LOG_LIST_LABEL, LOG_LIST_LABEL.steps)}
  <p class="text-muted-foreground text-[11.5px]">Read from Game.log and from the histories this app keeps, with "Read Game.log events", "Missions" and "Shard history" on. As many rows as fit. The game names a step only once it comes up, and never says which one is next. No money. On this PC's windows only: a paired device, a stream and the game overlay leave it out. A window that hides places shows numbers for the names.</p>
{:else if el.kind === 'sounds'}
  {@render words(`${uid}-label`, 'Label', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  <p class="text-muted-foreground text-[11.5px]">On, Critical only or Off for the alert sounds of this PC. On and Critical only also turn on In app + sound. Alerts still show while it is off. A paired device shows it but cannot change it.</p>
{:else if el.kind === 'app_switch'}
  {@render choose(`${uid}-switch`, 'Turns on and off', el.switch, SWITCH_IDS.filter((s) => s !== 'relay' || el.switch === 'relay' || !partNeeds.met.absent?.includes('relay')), (v) => v && onpatch({ switch: v }), SWITCH_LABEL, 'Pick one')}
  {@render choose(`${uid}-icon`, 'Icon', el.icon, ICONS, (v) => onpatch({ icon: v }), {}, 'Default')}
  <p class="text-muted-foreground text-[11.5px]">{SWITCH_ABOUT[el.switch]} Its name and state come from the app. Nothing goes to the game. A paired device says "Set on the PC"; a stream and the game overlay leave it out.</p>
{:else if el.kind === 'map'}
  {@render words(`${uid}-label`, 'Label', el.label, MAX_LABEL, (v) => onpatch({ label: v }, 'label'))}
  <p class="text-muted-foreground text-[11.5px]">Opens the place of the contract you track on StarOrg Lab's map, in this PC's browser: up to three places, else its system. It never shows the place's name. Nothing goes to the game. A paired device shows it but opens nothing.</p>
{/if}
{#if el.kind === 'button' || el.kind === 'toggle' || el.kind === 'selector' || el.kind === 'stepper' || el.kind === 'wheel' || el.kind === 'wheel_menu'}
  <p class="text-muted-foreground text-[11.5px]">One press sends one action. A rule changes what it shows and which action that is; it never presses by itself.</p>
{/if}

<SignalPicker bind:open={() => sigFor !== null, (v) => !v && (sigFor = null)} title="Pick a signal" filter={(d) => !sigFor || accepts(sigFor.use, d)} current={sigFor?.current ?? null} {values} onpick={(id) => { sigFor?.set(id); sigFor = null; }} />
<ActionPicker bind:open={() => actFor !== null, (v) => !v && (actFor = null)} current={actFor?.current ?? ''} onpick={(a) => { actFor?.set(a); actFor = null; }} />
