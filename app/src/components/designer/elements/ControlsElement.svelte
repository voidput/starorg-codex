<script lang="ts">
  /**
   * The controls built on the same key as `button`: `toggle` (a switch), `selector` (up to eight
   * choices, the one in force lit), `stepper` (minus and plus round a value) and `page` (moves
   * between the pages of the design) with `pages` (the overview of all, or Back): nothing goes to
   * the game, so they work on a view-only screen too. Every game press is ControlKey's: one press, one action, through the app's gate.
   */
  import { getContext } from 'svelte';
  import type { PageEl, PagesEl, SelectorEl, StepperEl, ToggleEl, WheelEl } from '@/lib/designer/panel';
  import { WHEEL_CORNERS, wheelFace, wheelForm, wheelStep, wheelWord, type WheelSector } from '@/lib/designer/wheel';
  import { FACE_STACK } from '@/lib/designer/look';
  import { aboutAction, blockedBy, gridFor, keyName, pageTarget, pagesTarget, pressLine, sliceName, unreadable, type KeyFaceView, type PageNav } from '@/lib/designer/keys';
  import { evalRule, ruleSignals, type RuleValues } from '@/lib/designer/rules';
  import { SENT_NONE, isSentId, sentWords } from '@/lib/designer/sent';
  import { defOf } from '@/lib/designer/pluginValues';
  import { isMissing, keyWord, readSignal, readingText, unitOf, whyMissing } from '@/lib/designer/values';
  import { readoutFit } from '@/lib/designer/fit';
  import { humanName } from '@/lib/telemetry';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import ControlKey from './ControlKey.svelte';
  import KeyFace from './KeyFace.svelte';
  import KeyStill from './KeyStill.svelte';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';
  import FigureText from './FigureText.svelte';
  import '../controls.css';

  type El = ToggleEl | SelectorEl | StepperEl | PageEl | PagesEl | WheelEl;
  let { el, values, rule, now, pressable, preview = false, px = 15, wide = 1 }: { el: El; values: TelemetrySignals | null; rule: RuleValues; now: number; pressable: boolean; preview?: boolean; px?: number; wide?: number } = $props();
  const utc = inUtc();

  let w = $state(0);
  let h = $state(0);
  const live = $derived(pressable && !preview);
  const nav = getContext<(() => PageNav) | undefined>('cockpit-pages');

  const shut = $derived(el.kind === 'page' || el.kind === 'pages' ? null : blockedBy(el.enabled, rule));
  const rules = $derived(el.kind === 'toggle' ? [el.when] : el.kind === 'selector' || el.kind === 'wheel' ? el.items.flatMap((c) => (c.when ? [c.when] : [])) : []);
  const lost = $derived(unreadable(rules, values));
  const lostWords = $derived(lost ? whyMissing(lost) : null);

  /** Each choice sets one value, so it can be pressed while the one in force is not known; not without a ship. */
  const gone = $derived(lost?.t === 'no_ship' || lost?.t === 'na');

  // toggle
  const on = $derived(el.kind === 'toggle' && !lost && evalRule(el.when, rule));
  /** Its rule reads what this app last sent, not what the game reports: said so, never lit. */
  const sentIds = $derived(el.kind === 'toggle' ? ruleSignals(el.when).filter(isSentId) : []);
  const sent = $derived(sentIds.length ? (sentIds.some((id) => rule[id] === 'NONE') ? SENT_NONE : sentWords(on ? 'ON' : 'OFF')) : '');
  const switchFace = $derived<KeyFaceView>({ look: lost ? 'unknown' : sent ? 'sent' : on ? 'on' : 'off', tone: null, label: el.kind === 'toggle' ? (el.label ?? keyName(humanName(on ? el.off : el.on))) : '', word: lost ? keyWord(lost) : sent ? sent : on ? 'ON' : 'OFF', icon: el.kind === 'toggle' ? (el.icon ?? aboutAction(el.on).icon) : undefined });

  /** What the switch sends now, where its own label says something else. */
  const switchHint = $derived(el.kind === 'toggle' && el.label ? pressLine(el.label, humanName(on ? el.off : el.on)) : '');

  // selector
  const head = $derived('label' in el && el.label && el.kind === 'selector' && h >= 90 ? Math.min(px * 1.1, h * 0.16) : 0);
  const grid = $derived(el.kind === 'selector' ? gridFor(el.items.length, w, h - head * 1.4) : { cols: 1, rows: 1 });
  /** A last row with fewer choices is stretched over the width: no hole. */
  const last = $derived(el.kind === 'selector' ? el.items.length - grid.cols * (grid.rows - 1) : 1);
  const spanOf = (i: number) => (i < grid.cols * (grid.rows - 1) ? last : grid.cols);

  // wheel: keys as sectors of a ring round the hub, the first at the top; unrolled into a grid of
  // flat segments, in the same order, where the ring has no room (lib/designer/wheel.ts wheelForm).
  const slices = $derived(el.kind === 'wheel' ? el.items : []);
  const names = $derived(slices.map((c) => ({ ...sliceName(c.label, humanName(c.action)), when: c.when, icon: c.icon ?? aboutAction(c.action).icon })));
  /** The look's face, or the plain one where the wide face would set a name or state under 11 px (wheelFace). */
  const wheelWide = $derived(el.kind === 'wheel' && w > 0 && h > 0 ? wheelFace(names, w, h, wide, !!el.label) : wide);
  const form = $derived(el.kind === 'wheel' && w > 0 && h > 0 ? wheelForm(names, w, h, wheelWide, !!el.label) : null);
  const ring = $derived(form?.form === 'ring' ? form : null);
  /** Each slice's face and what the hub says of it. */
  const wheelKeys = $derived(
    slices.map((c) => {
      const lit = !lost && !!c.when && evalRule(c.when, rule);
      const face: KeyFaceView = { look: lost ? (gone ? 'unknown' : 'plain') : lit ? 'on' : c.when ? 'off' : 'plain', tone: null, label: form?.names === false ? '' : c.label, word: lit ? wheelWord(form?.names !== false) : '', icon: c.icon ?? aboutAction(c.action).icon };
      const state = lost && c.when ? keyWord(lost) : lit ? 'ACTIVE' : c.when ? 'OFF' : '';
      return { c, face, lit, state, press: pressLine(c.label, humanName(c.action)), name: form?.names === false ? [c.label, lit ? 'ACTIVE' : ''].filter(Boolean).join(' ') : null };
    }),
  );
  const lits = $derived(wheelKeys.filter((k) => k.lit).length);
  /** The face the keys are fitted in: a wheel's own, else the panel's. */
  const keyWide = $derived(el.kind === 'wheel' ? wheelWide : wide);
  /** The longest name: every key's name is sized as if it were this one, so a wheel's names are one size. */
  const longest = $derived(form?.names === false ? undefined : slices.reduce((a, c) => (c.label.length > a.length ? c.label : a), ''));
  const stateful = $derived(slices.some((c) => !!c.when));
  /** The key the hub speaks of: the one under the pointer, else the focused one, else the last pressed. */
  let pointed = $state<number | null>(null);
  let focused = $state<number | null>(null);
  let pressed = $state<number | null>(null);
  let pressTimer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => () => {
    if (pressTimer) clearTimeout(pressTimer);
  });
  const told = $derived.by(() => {
    const i = pointed ?? focused ?? pressed;
    return i !== null && i < wheelKeys.length ? i : null;
  });
  const keyOf = (e: Event): number | null => {
    const s = e.target instanceof Element ? e.target.closest<HTMLElement>('[data-wheel-key]') : null;
    return s ? Number(s.dataset.i) : null;
  };
  function wheelPress(e: Event) {
    const i = keyOf(e);
    if (i === null) return;
    pressed = i;
    if (pressTimer) clearTimeout(pressTimer);
    pressTimer = setTimeout(() => (pressed = null), 4000);
  }
  /** The hub's words: the wheel's name, then the key it speaks of (name and state) or how many are lit. */
  const hub = $derived.by(() => {
    const k = told !== null ? wheelKeys[told] : null;
    if (k) return { key: `k${told}`, main: k.c.label, word: k.state, press: k.press, lit: k.lit };
    if (lost && stateful) return { key: 'lost', main: '', word: keyWord(lost), press: '', lit: false };
    if (stateful) return { key: `n${lits}`, main: String(lits), word: 'ACTIVE', press: '', lit: lits > 0 };
    return { key: 'name', main: '', word: '', press: '', lit: false };
  });
  /** Lines "Press: ..." takes across the hub at 11 px. */
  const hubLines = (text: string, side: number) => (text ? Math.ceil((text.length * 11 * 0.7 * wheelWide) / Math.max(1, side)) : 0);
  /** Its size: 11 px, or left out where its longest word would be cut. */
  const hubPress = (text: string, side: number) => (text && Math.max(...text.split(' ').map((x) => x.length)) * 11 * 0.7 * wheelWide <= side ? 11 : 0);
  /** The hub's type: what fits a square inside its circle, 11 px at least (or left out). */
  const hubType = $derived.by(() => {
    const side = ring ? ring.hub * Math.SQRT2 - 6 : 0;
    /** `want` px, less where `n` characters would not fit across. */
    const fitTo = (n: number, want: number, em: number) => (n ? Math.min(want, side / (n * em * wheelWide)) : 0);
    const small = Math.max(11, Math.min(px * 0.9, side * 0.15));
    const main = fitTo(hub.main.length, Math.max(11, Math.min(px * 1.6, side * (hub.main.length <= 3 ? 0.42 : 0.24))), 0.66);
    const word = fitTo(hub.word.length, small, 0.8);
    const label = el.label ? fitTo(el.label.length, hub.main || hub.word ? small : Math.max(11, Math.min(px * 1.3, side * 0.24)), 0.75) : 0;
    // 11 px at least, else left out; and no more lines than the hub holds.
    const ok = (v: number) => (v >= 11 ? v : 0);
    const press = hubPress(hub.press, side);
    const at = (l: number, wd: number, p: number) => ({ side, label: ok(l), main: ok(main), word: ok(wd), press: p });
    // What the slice sends goes before the wheel's name and the state (its own key shows that).
    const tries = [...(press ? [at(label, word, press), at(0, word, press), at(0, 0, press)] : []), at(label, word, 0)];
    return tries.find((o) => (o.label + o.main + o.word + o.press * hubLines(hub.press, side)) * 1.2 <= side) ?? at(0, word, 0);
  });
  /** A key's place, its outline per corner treatment (the look picks one, controls.css) and its face's room. */
  function slotStyle(s: WheelSector): string {
    const p = (d: string) => `path('${d}')`;
    const v = [`left:${s.box.x}px`, `top:${s.box.y}px`, `width:${s.box.w}px`, `height:${s.box.h}px`, `--ox:${s.ox}px`, `--oy:${s.oy}px`, `--ri:${s.ri}px`, `--ro:${s.ro}px`, `--tx:${s.room.x}px`, `--ty:${s.room.y}px`, `--tw:${s.room.w}px`, `--th:${s.room.h}px`];
    for (const c of WHEEL_CORNERS) v.push(`--wk-${c}:${p(s.shape[c])}`, `--wf-${c}:${p(s.fill[c])}`);
    return v.join(';');
  }
  let wheelBox = $state<HTMLDivElement | null>(null);
  /** Arrow keys go round the wheel; Tab still leaves it. */
  function wheelKey(e: KeyboardEvent) {
    if (el.kind !== 'wheel' || !wheelBox) return;
    const keys = [...wheelBox.querySelectorAll<HTMLElement>('[data-wheel-key] button')];
    const at = keys.findIndex((k) => k === document.activeElement || k.contains(document.activeElement));
    const next = wheelStep(Math.max(0, at), keys.length, e.key);
    if (next === null || at < 0) return;
    e.preventDefault();
    keys[next]?.focus();
  }

  // stepper
  const def = $derived(el.kind === 'stepper' && el.signal ? defOf(el.signal) : undefined);
  const r = $derived(el.kind === 'stepper' && el.signal ? readSignal(values, el.signal) : null);
  const value = $derived(el.kind === 'stepper' && r && !isMissing(r) ? readingText(r, def, { format: el.format, now, utc }) : '');
  const unit = $derived(el.kind === 'stepper' ? (el.unit ?? unitOf(def, el.format)) : '');
  const upright = $derived(h > w * 1.1);
  const mid = $derived(upright ? { w: w - 8, h: h - 2 * Math.min(h * 0.32, w * 0.8) - 8 } : { w: w - 2 * Math.min(w * 0.3, h * 1.2) - 12, h });
  const valueFit = $derived(readoutFit({ w: mid.w, h: mid.h, label: el.kind === 'stepper' ? (el.label ?? '') : '', value: value || '\u2013', unit, toneWord: '', labelPx: px, valuePx: px * 2.4, row: false, wide }));

  // page
  const target = $derived(el.kind === 'page' ? pageTarget(el, nav?.() ?? null) : el.kind === 'pages' ? pagesTarget(el, nav?.() ?? null) : null);
  function turn() {
    const n = nav?.();
    if (!n || !target || target.reason !== null || preview) return;
    if (el.kind === 'pages') (el.go === 'back' ? n.back : n.overview)?.();
    else if (target.index === null) n.follow();
    else n.go(target.index);
  }
  const ICON = { next: 'chevron-right', previous: 'chevron-left', follow: 'locate-fixed', named: undefined, overview: 'layers', back: 'arrow-left' } as const;
</script>

{#snippet key(action: string, face: KeyFaceView, name: string | null, knob: 'on' | 'off' | null = null, blocked: string | null = null, why = true, like: string | undefined = undefined, hint = '')}
  {#if live}
    <ControlKey {action} {face} {why} reason={shut ?? blocked} {knob} {name} {like} {hint} {px} wide={keyWide} />
  {:else}
    <KeyStill {face} {why} reason={shut ?? blocked} {knob} {like} {hint} {px} wide={keyWide} words="{name ?? ''} {humanName(action)}, {preview ? 'preview' : 'view only'}" />
  {/if}
{/snippet}

{#if el.kind === 'toggle'}
  <div class="cp-button">{@render key(on ? el.off : el.on, switchFace, null, on ? 'on' : 'off', lostWords, true, undefined, switchHint)}</div>
{:else if el.kind === 'selector'}
  <div class="cp-select" role="group" aria-label={el.label ?? 'Choice'} bind:clientWidth={w} bind:clientHeight={h} style:grid-template-rows={head ? 'auto minmax(0, 1fr)' : 'minmax(0, 1fr)'}>
    {#if head}<span class="cp-label cp-select-head" style:font-size="{head}px" aria-hidden="true">{el.label}</span>{/if}
    <div class="cp-choices" style:--cols={grid.cols * last} style:--rows={grid.rows}>
      {#each el.items as c, i (i)}
        {@const lit = !lost && !!c.when && evalRule(c.when, rule)}
        <span class="cp-choice" style:grid-column="span {spanOf(i)}">{@render key(c.action, { look: lost ? (gone ? 'unknown' : 'plain') : lit ? 'on' : 'off', tone: null, label: c.label, word: lit ? 'ACTIVE' : '', icon: c.icon ?? aboutAction(c.action).icon }, null, null, gone ? lostWords : null, true, undefined, pressLine(c.label, humanName(c.action)))}</span>
      {/each}
    </div>
  </div>
{:else if el.kind === 'wheel'}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions: the keys inside are the controls; the group only follows them for the hub. -->
  <div class="cp-wheel" data-form={form?.form} data-plain={wheelWide < wide || undefined} style={wheelWide < wide ? `--look-face: ${FACE_STACK.inter}; --look-value-face: ${FACE_STACK.inter}; --cp-face: 1; font-family: ${FACE_STACK.inter}` : undefined} role="group" aria-label={el.label ?? 'Wheel'} bind:this={wheelBox} bind:clientWidth={w} bind:clientHeight={h} onkeydown={wheelKey} onpointerover={(e) => (pointed = keyOf(e))} onpointerleave={() => (pointed = null)} onfocusin={(e) => (focused = keyOf(e))} onfocusout={() => (focused = null)} onclickcapture={wheelPress}>
    {#if ring}
      <svg class="cp-wheel-back" width={w} height={h} aria-hidden="true">
        <circle class="cp-wheel-well" cx={ring.cx} cy={ring.cy} r={ring.r} />
        <circle class="cp-wheel-hubdisc" cx={ring.cx} cy={ring.cy} r={ring.hub} />
      </svg>
      <div class="cp-wheel-hub" style:left="{ring.cx}px" style:top="{ring.cy}px" style:width="{hubType.side}px" style:height="{hubType.side}px" aria-hidden="true">
        {#if hubType.label}<span class="cp-wheel-hub-name" style:font-size="{hubType.label}px">{el.label}</span>{/if}
        {#key hub.key}
          <span class="cp-wheel-hub-now" data-lit={hub.lit || undefined}>
            {#if hubType.main && hub.main}<span class="cp-wheel-hub-main" style:font-size="{hubType.main}px">{hub.main}</span>{/if}
            {#if hubType.word && hub.word}<span class="cp-wheel-hub-word" style:font-size="{hubType.word}px">{hub.word}</span>{/if}
            {#if hubType.press && hub.press}<span class="cp-wheel-hub-press" style:font-size="{hubType.press}px">{hub.press}</span>{/if}
          </span>
        {/key}
      </div>
    {:else if form?.form === 'unrolled' && form.head}
      <div class="cp-wheel-head" style:height="{form.head}px" aria-hidden="true">
        <span class="cp-wheel-hub-name">{el.label}</span>
        {#key hub.key}
          <span class="cp-wheel-hub-now" data-lit={hub.lit || undefined}>{[hub.main, hub.word, hub.press].filter(Boolean).join(' ')}</span>
        {/key}
      </div>
    {/if}
    {#if form}
      {#each wheelKeys as k, i (i)}
        {#if form.sectors[i]}
          <span class="cp-wheel-slot" data-wheel-key data-i={i} style={slotStyle(form.sectors[i])}>
            {@render key(k.c.action, k.face, k.name, null, gone ? lostWords : null, false, longest, k.press)}
            <svg class="cp-wheel-mark" width={form.sectors[i].box.w} height={form.sectors[i].box.h} aria-hidden="true">
              {#each WHEEL_CORNERS as c (c)}<path data-corner={c} d={form.sectors[i].shape[c]} />{/each}
            </svg>
          </span>
        {/if}
      {/each}
    {/if}
  </div>
{:else if el.kind === 'stepper'}
  <div class="cp-stepper" role="group" aria-label={el.label ?? 'Less or more'} data-upright={upright || undefined} bind:clientWidth={w} bind:clientHeight={h}>
    {@render key(el.minus, { look: 'plain', tone: null, label: '', word: '', icon: 'minus' }, `${el.label ?? ''} less`.trim(), null, null, false)}
    <span class="cp-stepper-mid" data-unnamed={el.label && value && !valueFit.label ? el.label : undefined}>
      {#if el.label && valueFit.label}<span class="cp-label" style:font-size="{valueFit.labelPx}px" style:white-space={valueFit.lines === 2 ? 'normal' : undefined}>{el.label}</span>{/if}
      {#if r && isMissing(r)}<MissingFace {r} compact />
      {:else if value}<span class="cp-value" style:font-size="{valueFit.valuePx}px"><FigureText text={value} {unit} showUnit={valueFit.unit} /></span>{/if}
      {#if shut}<span class="cp-stepper-why">{shut}</span>{/if}
    </span>
    {@render key(el.plus, { look: 'plain', tone: null, label: '', word: '', icon: 'plus' }, `${el.label ?? ''} more`.trim(), null, null, false)}
  </div>
{:else if target && (el.kind === 'page' || el.kind === 'pages')}
  <div class="cp-button">
    <span class="cp-key" data-page data-look={target.on ? 'on' : 'off'} data-dim={(target.reason !== null && !(preview && !nav)) || undefined}>
      {#if preview}
        <span class="cp-ab"><span class="ab-btn"><KeyFace face={{ look: target.on ? 'on' : 'off', tone: null, label: target.label, word: '', icon: el.icon ?? ICON[el.go] }} {px} {wide} /></span></span>
      {:else}
        <button type="button" class="cp-ab ab-btn" aria-disabled={target.reason !== null ? 'true' : undefined} aria-current={target.on && el.go === 'named' ? 'page' : undefined} aria-haspopup={el.go === 'overview' ? 'dialog' : undefined} aria-expanded={el.go === 'overview' ? target.on : undefined} onclick={turn}>
          <KeyFace face={{ look: target.on ? 'on' : 'off', tone: null, label: target.label, word: target.on ? (el.go === 'follow' ? 'ON' : el.go === 'overview' ? 'OPEN' : 'HERE') : '', icon: el.icon ?? ICON[el.go] }} note={target.reason ?? ''} {px} {wide} />
        </button>
      {/if}
    </span>
  </div>
{/if}
