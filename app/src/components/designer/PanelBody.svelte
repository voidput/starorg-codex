<script lang="ts">
  /**
   * A panel document drawn (docs/plans/specs/v2-panel-designer.md 3, 4) from values it is given:
   * the one drawing shared by the app (CustomPanel.svelte, over the window's signal store) and the
   * stream overlay's panel page (PanelOverlayApp.svelte, over its event stream). It reads no store
   * and calls nothing: `values` (the signals answer), `rule` (the same in the shape rules read),
   * `now` and `stale` come from the caller. Buttons and history lines need the app (its press
   * book, its history ring): the caller passes `button` / `spark`; without them a button draws as
   * its state lamp and a history line as N/A.
   * An indicator with a `press` gets the caller's `press` laid over it, else it is only read.
   *
   * - `elementsFor(panel, rule, shape)` decides what shows (rules, stacks, the arrangement for the
   *   tile's own shape); each element sits on the 24 by 24 inner grid, drawn by its own component
   *   under ./elements.
   * - Look: `lookToCssVars` on the wrapper; elements are styled only through those variables
   *   (./customPanel.css). The enumerated tokens are read into data attributes (CSS cannot branch
   *   on a variable's value).
   * - `turn`: the panel's place on its page, for a look with a palette (lib/designer/palette.ts).
   * - `input`: `view` draws every button as its state lamp; `touch` keeps 44 px targets.
   * - `context`: outside the panel's `needs` (its activities, then its seats, read from
   *   `game.mode` in `values`; lib/designer/seat.ts), one line shows instead of the elements: its
   *   `empty` words, else "Pilot seat only" and the like, else "Not now". No context (the editor,
   *   previews, overlays, a replay) or a seat not known yet: drawn.
   * - Stale dims the panel and says STALE.
   * - A panel with any part on a plugin's live value says "from <plugin>" beside its title, bare
   *   panels too (docs/plans/specs/plugin-sandbox.md 22.11): the app's name for the plugin, in
   *   colours of its own (look.ts `sureColours`). No look, title or rule takes it away.
   * - Motion (customPanel.css `--panel-*`, docs/plans/specs/ui-ux-redesign.md 3.4): values ease to
   *   their new level, states and messages cross over, keys give under a press; nothing moves when
   *   the panel is first drawn, nor when a stack turns over (its new case is drawn as it is). Under
   *   reduced motion, in performance mode and in a look without motion (`data-motion='none'`):
   *   effects off and no transitions, every state still shown.
   */
  import type { Snippet } from 'svelte';
  import type { FollowPage } from '@/lib/followPage';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { accepts, elementsFor, type ControlEl, type DrawElement, type LampItem, type LogbookEl, type Panel, type SparkEl, type TextSize, SESSION_SIGNAL, signalsOf, isBare } from '@/lib/designer/panel';
  import { BODY_SIGNALS } from '@/lib/designer/body';
  import { JUMP_SIGNALS } from '@/lib/designer/jumpView';
  import { QT_FLOOR_PC } from '@/lib/designer/qtFloorPart';
  import { FACE_STACK, lookToCssVars, parseColour, sureColours, type Look } from '@/lib/designer/look';
  import { elementTurn, elementVars, rowVars, turnLook } from '@/lib/designer/palette';
  import { pressable as canPress, shapeOf, type InputKind } from '@/lib/designer/screenShape';
  import { defOf, originWords } from '@/lib/designer/pluginValues';
  import type { SignalDef } from '@/lib/designer/signals';
  import { bannerSilent, type ChartHistory } from '@/lib/designer/instruments';
  import { FACE_WIDTH, MIN_WORD_PX, SIZE_FACTOR, labelSize, namesTight, wordPx, textWidth, titleNotch, titleRoom, titleShare } from '@/lib/designer/fit';
  import type { RuleValues } from '@/lib/designer/rules';
  import { NO_TEAM, type HelpHost, type TeamFeed } from '@/lib/designer/team';
  import { navGone, ownNavTitle } from '@/lib/designer/nav';
  import { READY_TIMERS_TITLE, timersGone } from '@/lib/designer/timersPart';
  import { READY_DAYLIGHT_TITLE, daylightGone } from '@/lib/designer/daylightPart';
  import { SILENT_SHORT, neverShown, readSignal, toneFor, whySilent, type Reading } from '@/lib/designer/values';
  import ReadoutElement from './elements/ReadoutElement.svelte';
  import TextElement from './elements/TextElement.svelte';
  import BarElement from './elements/BarElement.svelte';
  import GaugeElement from './elements/GaugeElement.svelte';
  import TapeElement from './elements/TapeElement.svelte';
  import CompassElement from './elements/CompassElement.svelte';
  import type { Instrument } from '@/lib/designer/instrumentStyle';
  import LampFace from './elements/LampFace.svelte';
  import LampsElement from './elements/LampsElement.svelte';
  import ShieldElement from './elements/ShieldElement.svelte';
  import TimerElement from './elements/TimerElement.svelte';
  import PartyElement from './elements/PartyElement.svelte';
  import SquadElement from './elements/SquadElement.svelte';
  import TargetElement from './elements/TargetElement.svelte';
  import HelpElement from './elements/HelpElement.svelte';
  import GunsElement from './elements/GunsElement.svelte';
  import NavStripElement from './elements/NavStripElement.svelte';
  import NavRadarElement from './elements/NavRadarElement.svelte';
  import TimersElement from './elements/TimersElement.svelte';
  import DaylightElement from './elements/DaylightElement.svelte';
  import ListElement from './elements/ListElement.svelte';
  import FrameElement from './elements/FrameElement.svelte';
  import PlaceholderElement from './elements/PlaceholderElement.svelte';
  import MissingFace from './elements/MissingFace.svelte';
  import LevelsElement from './elements/LevelsElement.svelte';
  import DialElement from './elements/DialElement.svelte';
  import StepsElement from './elements/StepsElement.svelte';
  import ProgressElement from './elements/ProgressElement.svelte';
  import ChartElement from './elements/ChartElement.svelte';
  import BannerElement from './elements/BannerElement.svelte';
  import ClockElement from './elements/ClockElement.svelte';
  import ShipElement from './elements/ShipElement.svelte';
  import BodyElement from './elements/BodyElement.svelte';
  import JumpViewElement from './elements/JumpViewElement.svelte';
  import QtFloorElement from './elements/QtFloorElement.svelte';
  import { provideKeysOff } from '@/lib/designer/keysOff.svelte';
  import { outsideOf, outsideWords, seatNow } from '@/lib/designer/seat';
  import './customPanel.css';
  import './instruments.css';
  import './instrumentStyle.css';
  import './palette.css';
  import './jumpView.css';

  let {
    panel,
    look,
    values,
    rule,
    now,
    stale,
    input = 'pointer',
    context = null,
    preview = false, overlay = false, nobox = false,
    performance = false,
    scale = 1,
    own = 1,
    turn = 0,
    button = undefined,
    press = undefined,
    spark = undefined,
    history = undefined,
    team = NO_TEAM,
    teamNow = undefined,
    help = null,
    game = null,
    row = false,
    class: klass = '',
  }: {
    panel: Panel;
    look: Look;
    values: TelemetrySignals | null;
    rule: RuleValues;
    /** A clock to the second (timers, clocks). */
    now: number;
    stale: boolean;
    input?: InputKind;
    context?: FollowPage | null;
    /** Drawn as on a stream or over the game: nothing under a bare panel. */ overlay?: boolean; preview?: boolean;
    /** An overlay part's "No box" (overlayDesigns.ts `bare`): no title, plate or frame, everything outlined in the look's own ground. */
    nobox?: boolean;
    /** The overlay's performance mode: effects and backdrops off. */
    performance?: boolean;
    /** How much larger the look's type is drawn (lib/designer/fit.ts `surfaceScale`): the screen's, not the panel's. */
    scale?: number;
    /** An overlay part's own size (overlayDesigns.ts `scale`): everything drawn this much larger, on top of `scale`. */
    own?: number;
    turn?: number;
    button?: Snippet<[ControlEl | LogbookEl, { values: TelemetrySignals | null; rule: RuleValues; now: number; pressable: boolean; preview: boolean; px: number; wide: number }]>;
    /** The press laid over an indicator (or a lamp of a grid) that has one; without it, and on a view-only screen, the indicator alone is drawn. */
    press?: Snippet<[DrawElement | LampItem, { rule: RuleValues; now: number; pressable: boolean; preview: boolean }]>;
    spark?: Snippet<[SparkEl, boolean]>;
    /** The samples a chart draws; undefined: a chart keeps what it sees itself (the overlay). */
    history?: ChartHistory | null;
    /** The player's team, for the team parts (lib/designer/team.ts), and the clock its times run by (`now` when not given). */
    team?: TeamFeed;
    teamNow?: number;
    /** What the Need help key calls; null: no key. */
    help?: HelpHost | null;
    /**
     * Over the game (GameOverlayApp.svelte): `live` the overlay, `made_up` its Preview; null
     * elsewhere. A Navigation part's hint names the over-the-game switch there, and over the live
     * game a part with nothing to guide by draws nothing: no title and no plate either, unless the
     * player gave the panel a title of its own (lib/designer/nav.ts `navGone`, `ownNavTitle`).
     */
    game?: 'live' | 'made_up' | null;
    /** The header row (HeaderRow.svelte): no title and no plate without a title of its own, whatever is in it. */
    row?: boolean;
    class?: string;
  } = $props();

  const uid = $props.id();
  let reduced = $state(false);
  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const m = matchMedia('(prefers-reduced-motion: reduce)');
    reduced = m.matches;
    const on = () => (reduced = m.matches);
    m.addEventListener('change', on);
    return () => m.removeEventListener('change', on);
  });

  let w = $state(0);
  let h = $state(0);
  const shape = $derived(shapeOf(w, h) ?? undefined);
  const shown = $derived<DrawElement[]>(elementsFor(panel, rule, shape));
  // A primitive first: a new answer with the same seat changes nothing here.
  const seat = $derived(preview ? null : seatNow(values));
  const outside = $derived(outsideOf(panel.needs, context, seat) !== null);

  /** The face's width: words are fitted by their length in characters. */
  const wide = $derived(FACE_WIDTH[look?.type?.face] ?? 1);
  const base = $derived(lookToCssVars(turnLook(look, turn), { reducedMotion: reduced, performance }));
  /** The type, bars, icons and gaps: the screen's size times the part's own. */
  const k = $derived(scale * own);
  const px = (v: string | undefined, d: number) => (parseInt(v ?? '', 10) || d) * k;
  const labelPx = $derived(labelSize(px(base['--look-label-size'], 14) / k, scale, wide, own));
  const valuePx = $derived(px(base['--look-value-size'], 18));
  const vars = $derived<Record<string, string>>({ ...base, ...rowVars(look, turn), '--look-label-size': `${labelPx}px`, '--look-value-size': `${valuePx}px`, '--cp-k': String(k), '--cp-face': String(wide) });
  const style = $derived(Object.entries(vars).map(([k, v]) => `${k}: ${v}`).join('; '));
  const railCount = $derived(Number(base['--look-rail-count'] ?? '0') || 0);
  /** Names too long for a wide face in this panel: its body is set in the plain one. */
  const plain = $derived(namesTight(shown, w, wide, vars['--look-readout-variant']));
  const cellWide = $derived(plain ? 1 : wide);
  /** The form of the look's scales (lib/designer/instrumentStyle.ts). */
  const instrument = $derived((vars['--look-instrument-variant'] ?? 'classic') as Instrument);
  const bodyFace = $derived(plain ? `--look-face: ${FACE_STACK.inter}; --look-value-face: ${FACE_STACK.inter}; --cp-face: 1; font-family: ${FACE_STACK.inter}` : undefined);
  const title = $derived(panel.title ?? panel.name);
  /** Whose live values it shows, of every arrangement and whatever its rules show now; null: no plugin's. */
  const from = $derived(originWords(signalsOf(panel)));
  const sure = $derived(sureColours(look));
  const share = $derived(titleShare(titleRoom(w, look.frame, stale ? 70 * k : 0), title.length, from));
  const titleW = $derived(share.room);
  /** The title too, where even 11 px of the wide face would cut it. */
  const titlePlain = $derived(wide > 1 && w > 0 && textWidth(title.length, MIN_WORD_PX, true) * wide > titleW);
  const pressable = $derived(canPress(input));
  /** Indicators take a press here, or (a preview) show that they would. */
  const presses = $derived(!!press && (pressable || preview));

  /** Its text size; a team part's `size` is how much of a member it shows, not a text size. */
  const sizeOf = (e: DrawElement): TextSize | undefined => ('size' in e && e.kind !== 'party' && e.kind !== 'fleet' ? e.size : undefined);
  /** An element's own type sizes: the look's, times its `size`. */
  const typeOf = (e: DrawElement) => {
    const f = SIZE_FACTOR[sizeOf(e) ?? 'm'];
    return { label: Math.round(labelPx * f.label * 10) / 10, value: Math.round(valuePx * f.value * 10) / 10 };
  };
  /** The element's place on the 24 by 24 grid, and its type sizes when it has its own. */
  const place = (e: DrawElement) => {
    const t = typeOf(e);
    const own = (sizeOf(e) ?? 'm') !== 'm' ? `; --look-label-size: ${t.label}px; --look-value-size: ${t.value}px` : '';
    return `grid-column: ${e.at[0] + 1} / span ${e.at[2]}; grid-row: ${e.at[1] + 1} / span ${e.at[3]}${own}${elementVars(look, elementTurn(look, turn, e))}`;
  };

  type Bound = { r: Reading; def: SignalDef | undefined; wrong: boolean };
  function boundOf(e: DrawElement): Bound {
    if (!('signal' in e) || !e.signal) return { r: { t: 'na' }, def: undefined, wrong: false };
    const def = defOf(e.signal);
    const kind = e.kind === 'lamp' ? 'lamp_item' : e.kind;
    return { r: readSignal(values, e.signal), def, wrong: !!def && !neverShown(def) && !accepts(kind, def) };
  }
  /** Why nothing here can be read, said once for the panel; null while anything is there. */
  const silent = $derived.by(() => {
    if (outside) return null;
    const ids = signalsOf({ ...panel, elements: shown as Panel['elements'], shapes: undefined });
    // What the panel draws, without what only its rules look at.
    const drawn = shown.flatMap((e) => (e.kind === 'clock' && e.zone === 'session' ? [SESSION_SIGNAL] : e.kind === 'body' ? [...BODY_SIGNALS] : e.kind === 'jump_view' ? [...JUMP_SIGNALS] : e.kind === 'qt_floor' ? [...QT_FLOOR_PC] : 'signal' in e && e.signal ? [e.signal] : 'items' in e ? (e.items as readonly object[]).flatMap((x) => ('signal' in x ? [x.signal as string] : [])) : []));
    return whySilent(ids, drawn, values);
  });
  /** That line as far as it fits beside the title: whole, short, or for screen readers only. */
  const note = $derived.by(() => {
    // A message says it itself, and so do the navigation parts.
    if (!silent || shown.every((e) => e.kind === 'banner' || e.kind === 'nav_strip' || e.kind === 'nav_radar' || e.kind === 'timers' || e.kind === 'daylight')) return null;
    const used = textWidth(title.length, labelPx, true) * wide;
    const room = w - used - titleNotch(look.frame) - 16 - (stale ? 70 * k : 0) - share.took;
    return [silent, SILENT_SHORT[silent] ?? silent].find((t) => textWidth(t.length, 11) * wide <= room) ?? '';
  });
  /** Why some of its keys cannot be pressed now, once for the panel (the keys only dim): "Not available now". */
  const keysOff = provideKeysOff();
  const offNote = $derived(keysOff.words.filter((t) => t !== silent).join(' · '));
  /** Over the live game every element is a Navigation part that draws nothing now. */
  const navAway = $derived(game === 'live' && !preview && shown.length > 0 && shown.every((e) => (e.kind === 'nav_strip' || e.kind === 'nav_radar') && navGone(e.kind, values, true)));
  /** Where the Timers part is quiet (timersPart.ts `timersGone`): over the live game, and where team parts are (a stream). */
  const quiet = $derived((game === 'live' && !preview) || !!team.quiet);
  /** The same for the Timers and Light at a place parts: every element is one that draws nothing now. */
  const partsAway = $derived(
    shown.length > 0 &&
      shown.every((e) => (e.kind === 'timers' && timersGone(values, now, !!e.started, quiet)) || (e.kind === 'daylight' && daylightGone(values, game === 'live' && !preview)) || ((e.kind === 'nav_strip' || e.kind === 'nav_radar') && game === 'live' && !preview && navGone(e.kind, values, true))) &&
      shown.some((e) => e.kind === 'timers' || e.kind === 'daylight'),
  );
  const ownTitle = $derived(ownNavTitle(panel.title) && panel.title !== READY_TIMERS_TITLE && panel.title !== READY_DAYLIGHT_TITLE);
  /** Messages alone, none of which has anything to say or calm words to fall back on: nothing is drawn until one is needed. Not in a preview, which shows what the panel is. */
  const messagesAway = $derived(!preview && shown.length > 0 && shown.every((e) => e.kind === 'banner' && bannerSilent(e, rule, values)));
  /** Back from quiet: the plate and title come in once, softly (customPanel.css `data-woke`); the message has its own fade. */
  let woke = $state(false);
  let wasAway = false;
  $effect.pre(() => {
    const away = messagesAway;
    if (away) woke = false;
    else if (wasAway) woke = true;
    wasAway = away;
  });
  /** Page keys, and a message line without a title, say what they are: no title and no plate. So does such a Navigation part, and a quiet message panel. */
  const bare = $derived(nobox || isBare(panel) || (navAway && !ownNavTitle(panel.title)) || (partsAway && !ownTitle) || messagesAway || (row && !panel.title));
  // Keyed by place, kind and signal: another element at the same place (a tile that changed shape, a
  // stack that turned over) is drawn anew. By place alone the old drawing was fed the new element's
  // fields on its way out, and Svelte's list update threw ("reading 'e'").
  /**
   * The one element that moves while a state lasts (the jump view) stands still where nothing may move on
   * its own: without motion (look, reduced motion, performance mode), over the game and on a stream.
   */
  const stillParts = $derived(vars['--look-motion'] === 'none' || game !== null || !!team.quiet);
  const items = $derived(shown.map((e, i) => ({ k: `${i} ${e.kind} ${'signal' in e ? e.signal : ''}`, e })));
</script>

{#snippet over(e: DrawElement | LampItem)}
  {#if press && presses && 'press' in e && e.press}{@render press(e, { rule, now, pressable: pressable && !preview, preview })}{/if}
{/snippet}

<section
  class={['cp', klass]}
  {style}
  aria-labelledby="{uid}-title"
  data-frame={vars['--look-frame']}
  data-title-at={vars['--look-title-at']}
  data-rail={vars['--look-rail']}
  data-rail-marks={vars['--look-rail-marks']}
  data-frame-marks={vars['--look-frame-marks']}
  data-edge-double={vars['--look-edge-double']}
  data-corner={vars['--look-corner']}
  data-backdrop={vars['--look-backdrop']}
  data-glow-on={vars['--look-glow-on']}
  data-motion={vars['--look-motion']}
  data-bar={vars['--look-bar-variant']}
  data-instrument={instrument}
  data-gauge={vars['--look-gauge-variant']}
  data-readout={vars['--look-readout-variant']}
  data-lamp={vars['--look-lamp-variant']}
  data-button={vars['--look-button-variant']}
  data-tape={vars['--look-tape-variant']}
  data-spread={vars['--look-spread']}
  data-rows={vars['--look-rows']}
  data-keys={vars['--look-keys']}
  data-input={input}
  data-stale={stale || undefined}
  data-bare={bare || undefined}
  data-nobox={nobox || undefined}
  style:--cp-halo={nobox ? sureColours(look).plate : undefined}
  data-ground={(bare && !overlay && game === null && !team.quiet && (parseColour(look.colour.bg)?.[3] ?? 1) < 1) || undefined}
  data-black={/^#000000(ff)?$/i.test(look.colour.surface) || undefined}
  data-woke={woke || undefined}
  data-from={from ? '' : undefined}
>
  {#if vars['--look-rail'] !== 'off' && railCount > 0}
    <span class="cp-rail" aria-hidden="true">
      {#each Array.from({ length: railCount }, (_, i) => i + 1) as i (i)}<span class="cp-rail-block" style:background="var(--look-rail-{i})"></span>{/each}
    </span>
  {/if}
  <header class={bare && !from ? 'cp-sr' : 'cp-head'} data-wrap={share.wrap || undefined}>
    <h3 id="{uid}-title" class={['cp-title', bare && 'cp-sr']} style:font-size="{wordPx(title.length, titleW / (titlePlain ? 1 : wide), labelPx)}px" style:font-family={titlePlain ? FACE_STACK.inter : undefined}>{title}</h3>
    {#if from}<span class="cp-from" style:color={sure.ink} style:background={sure.plate} style:font-family={FACE_STACK.inter}>{from}</span>{/if}
    {#if note !== null}<span class={note && !bare ? 'cp-nodata' : 'cp-sr'}>{note || silent}</span>{/if}
    {#if offNote && !bare}<span class="cp-nodata" data-keys-off>{offNote}</span>{/if}
    {#if stale}<span class="cp-stale">STALE</span>{/if}
  </header>
  <div class="cp-body" style={bodyFace} bind:clientWidth={w} bind:clientHeight={h}>
    {#if outside}
      <p class="cp-empty">{outsideWords(panel.needs)}</p>
    {:else}
      {#each items as { k, e } (k)}
        <!-- Its own reading: another signal of the panel does not redraw it. -->
        {@const b = boundOf(e)}
        <div class="cp-el" data-kind={e.kind} data-at={e.at.join(' ')} data-reads={'signal' in e ? e.signal : 'action' in e ? e.action : undefined} data-size={sizeOf(e)} data-press={(presses && 'press' in e && !!e.press) || undefined} style={place(e)}>
          {#if e.kind === 'readout'}
            <ReadoutElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} {now} labelPx={typeOf(e).label} valuePx={typeOf(e).value} variant={vars['--look-readout-variant'] ?? 'plain'} rows={vars['--look-rows'] === 'on'} wide={cellWide} />
          {:else if e.kind === 'text'}
            <TextElement el={e} />
          {:else if e.kind === 'bar'}
            <BarElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} {values} {now} {stale} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'gauge'}
            <GaugeElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} {values} {now} {stale} variant={vars['--look-gauge-variant'] ?? 'arc'} {instrument} />
          {:else if e.kind === 'tape'}
            <TapeElement el={e} r={b.r} def={b.def} wrong={b.wrong} variant={vars['--look-tape-variant'] ?? 'ticks'} {instrument} flip={e.at[0] === 0 && e.at[2] < 24} labelPx={typeOf(e).label} />
          {:else if e.kind === 'compass'}
            <CompassElement el={e} r={b.r} def={b.def} wrong={b.wrong} {instrument} />
          {:else if e.kind === 'lamp'}
            <LampFace label={e.label ?? e.signal.split('.').at(-1) ?? ''} icon={e.icon} map={e.map} r={b.r} def={b.def} tone={toneFor(b.r, undefined, b.def)} wrong={b.wrong} />
          {:else if e.kind === 'lamps'}
            <LampsElement el={e} {values} wide={cellWide} over={presses ? over : undefined} />
          {:else if e.kind === 'shield'}
            <ShieldElement el={e} r={b.r} def={b.def} wrong={b.wrong} {values} {instrument} />
          {:else if e.kind === 'spark'}
            {#if spark}{@render spark(e, b.wrong || !b.def)}{:else}<MissingFace r={{ t: 'na' }} />{/if}
          {:else if e.kind === 'timer'}
            <TimerElement el={e} r={b.r} def={b.def} wrong={b.wrong} {now} />
          {:else if e.kind === 'list'}
            <ListElement el={e} r={b.r} wrong={b.wrong} {now} />
          {:else if e.kind === 'guns'}
            <GunsElement el={e} {values} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'nav_strip'}
            <NavStripElement {values} plain={e.plain} labelPx={typeOf(e).label} valuePx={typeOf(e).value} wide={cellWide} where={game ? 'game' : 'own'} live={game === 'live' && !preview} />
          {:else if e.kind === 'nav_radar'}
            <NavRadarElement {values} labelPx={typeOf(e).label} wide={cellWide} where={game ? 'game' : 'own'} live={game === 'live' && !preview} />
          {:else if e.kind === 'timers'}
            <TimersElement el={e} {values} {now} labelPx={typeOf(e).label} wide={cellWide} {quiet} />
          {:else if e.kind === 'daylight'}
            <DaylightElement {values} {now} labelPx={typeOf(e).label} valuePx={typeOf(e).value} wide={cellWide} where={game ? 'game' : 'own'} live={game === 'live' && !preview} />
          {:else if e.kind === 'party' || e.kind === 'fleet'}
            <PartyElement el={e} feed={team} now={teamNow ?? now} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'target'}
            <TargetElement el={e} feed={team} now={teamNow ?? now} labelPx={typeOf(e).label} valuePx={typeOf(e).value} wide={cellWide} />
          {:else if e.kind === 'squad'}
            <SquadElement el={e} feed={team} labelPx={typeOf(e).label} />
          {:else if e.kind === 'help'}
            <HelpElement el={e} feed={team} now={teamNow ?? now} host={help} pressable={pressable && !preview} {preview} labelPx={typeOf(e).label} />
          {:else if e.kind === 'button'}
            {#if button}{@render button(e, { values, rule, now, pressable: pressable && !preview, preview, px: labelPx * 1.05, wide: cellWide })}{:else}<LampFace label={e.label ?? 'Button'} icon={e.icon} r={e.state ? readSignal(values, e.state) : { t: 'na' }} def={e.state ? defOf(e.state) : undefined} tone={null} />{/if}
          {:else if e.kind === 'app_switch'}
            {#if button}{@render button(e, { values, rule, now, pressable: pressable && !preview, preview, px: typeOf(e).label * 1.05, wide: cellWide })}{:else}<TextElement el={{ kind: 'text', at: e.at, text: 'Set on the PC' }} />{/if}
          {:else if e.kind === 'toggle' || e.kind === 'selector' || e.kind === 'stepper' || e.kind === 'page' || e.kind === 'pages' || e.kind === 'sounds' || e.kind === 'map' || e.kind === 'wheel' || e.kind === 'wheel_menu' || e.kind === 'emotes'}
            {#if button}{@render button(e, { values, rule, now, pressable: pressable && !preview, preview, px: labelPx * 1.05, wide: cellWide })}{:else}<TextElement el={{ kind: 'text', at: e.at, text: 'label' in e && e.label ? e.label : 'Control' }} />{/if}
          {:else if e.kind === 'logbook'}
            {#if button}{@render button(e, { values, rule, now, pressable: false, preview, px: typeOf(e).label, wide: cellWide })}{:else}<TextElement el={{ kind: 'text', at: e.at, text: 'On the PC only' }} />{/if}
          {:else if e.kind === 'levels'}
            <LevelsElement el={e} {values} {now} {stale} variant={vars['--look-gauge-variant'] ?? 'arc'} {instrument} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'dial'}
            <DialElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} {values} {now} {instrument} labelPx={typeOf(e).label} valuePx={typeOf(e).value} wide={cellWide} />
          {:else if e.kind === 'steps'}
            <StepsElement el={e} {values} {rule} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'progress'}
            <ProgressElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} {values} {now} labelPx={typeOf(e).label} valuePx={typeOf(e).value} wide={cellWide} />
          {:else if e.kind === 'chart'}
            <ChartElement el={e} {values} {now} {history} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'banner'}
            <BannerElement el={e} {values} {rule} wide={cellWide} goal={valuePx * 2.6} caps={look.type.caps} />
          {:else if e.kind === 'clock'}
            <ClockElement el={e} {values} {now} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'ship'}
            <ShipElement el={e} {instrument} r={b.r} wrong={b.wrong} {values} labelPx={typeOf(e).label} wide={cellWide} />
          {:else if e.kind === 'body'}
            <BodyElement el={e} {values} labelPx={typeOf(e).label} />
          {:else if e.kind === 'jump_view'}
            <JumpViewElement el={e} {values} {now} {look} still={stillParts} labelPx={typeOf(e).label} valuePx={typeOf(e).value} wide={cellWide} />
          {:else if e.kind === 'qt_floor'}
            <QtFloorElement {values} labelPx={typeOf(e).label} valuePx={typeOf(e).value} wide={cellWide} />
          {:else if e.kind === 'frame'}
            <FrameElement el={e} />
          {:else}
            <PlaceholderElement el={e} />
          {/if}
          {@render over(e)}
        </div>
      {/each}
    {/if}
  </div>
</section>
