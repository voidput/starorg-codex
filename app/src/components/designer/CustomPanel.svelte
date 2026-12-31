<script lang="ts">
  /**
   * A user-made (or built-in) panel in the app (docs/plans/specs/v2-panel-designer.md 3, 4): the
   * shared drawing (PanelBody.svelte) over the window's one signal store
   * (lib/stores/signals.svelte.ts), held while this panel is mounted; `sample` (a fixed answer,
   * the designer's sample data) replaces it and polls nothing. Buttons are the app's ActionButton
   * behind its gate (ButtonElement), the press of an indicator the same gate laid over it (PressKey), history lines the graphs' ring (SparkElement).
   */
  import type { FollowPage } from '@/lib/followPage';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { SPARK_SERIES, TEAM_KINDS, walk, type ControlEl, type DrawElement, type LampItem, type LogbookEl, type Panel } from '@/lib/designer/panel';
  import { CHART_SCALE, sampleHistory, type ChartHistory } from '@/lib/designer/instruments';
  import type { RuleValues } from '@/lib/designer/rules';
  import type { TelemetrySeriesKey } from '@/lib/contract/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import type { Look } from '@/lib/designer/look';
  import type { InputKind } from '@/lib/designer/shapes';
  import { isStale, readSignal, toRuleValues } from '@/lib/designer/values';
  import { withPcHidden } from '@/lib/designer/pcValues';
  import { signals } from '@/lib/stores/signals.svelte';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import { team } from '@/lib/stores/team.svelte';
  import { SAMPLE_TEAM, type TeamFeed } from '@/lib/designer/team';
  import PanelBody from './PanelBody.svelte';
  import ButtonElement from './elements/ButtonElement.svelte';
  import ControlsElement from './elements/ControlsElement.svelte';
  import PressKey from './elements/PressKey.svelte';
  import WheelMenuElement from './elements/WheelMenuElement.svelte';
  import EmotesElement from './elements/EmotesElement.svelte';
  import SoundsElement from './elements/SoundsElement.svelte';
  import AppSwitchElement from './elements/AppSwitchElement.svelte';
  import LogbookElement from './elements/LogbookElement.svelte';
  import MapElement from './elements/MapElement.svelte';
  import SparkElement from './elements/SparkElement.svelte';

  let {
    panel,
    look,
    sample = undefined,
    input = 'pointer',
    context = null,
    preview = false,
    scale = 1,
    turn = 0,
    hidePc = undefined,
    row = false,
    class: klass = '',
  }: {
    panel: Panel;
    look: Look;
    /** A fixed answer instead of the live store (null: NO DATA everywhere). */
    sample?: TelemetrySignals | null;
    input?: InputKind;
    context?: FollowPage | null;
    /** The designer's drawings: buttons drawn in their look, never pressable, no control states read. */
    preview?: boolean;
    /** The screen's type scale (lib/designer/fit.ts `surfaceScale`); 1 for a panel on its own. */
    scale?: number;
    /** The panel's place on its page: which accent of a look's palette it starts at. */
    turn?: number;
    /** This window hides place, destination and climb height (viewer.ts `VIEW_PLACES_KEY`); left out (the designer's live previews): the main window's switch. */
    hidePc?: boolean;
    /** The header row (PanelBody.svelte). */
    row?: boolean;
    class?: string;
  } = $props();

  const live = $derived(sample === undefined);
  // A primitive dependency: mounting a live panel holds the poller, unmounting lets it go.
  $effect(() => {
    if (!live) return;
    return signals.hold();
  });

  // Read signal by signal: an answer redraws only what changed (signals.svelte.ts `live`).
  const given = $derived(live ? signals.live : (sample ?? null));
  const mainPlaces = viewPlaces('main');
  const values = $derived(live && (hidePc ?? !mainPlaces.on) ? withPcHidden(given) : given);
  const rule = $derived(live ? signals.liveRule : toRuleValues(sample ?? null));
  // The store's clock moves with every read (5 Hz); elements read it to the second only, so an
  // unchanged answer redraws a clock or a timer once a second and nothing else.
  const clock = $derived(live ? signals.now : (sample?.at_ms ?? Date.now()));
  const now = $derived(Math.floor(clock / 1000) * 1000);
  // A chart's samples: the app's history ring, watched only while a chart is on the panel; the
  // designer's sample data gets a made-up past that ends at the value shown.
  const charted = $derived.by(() => {
    const ids = new Set<string>();
    for (const els of [panel.elements, ...Object.values(panel.shapes ?? {}).map((x) => x!.elements)])
      walk(els, '', (e) => (e.kind === 'chart' ? e.items.forEach((i) => ids.add(i.signal)) : e.kind === 'spark' && ids.add(e.signal)));
    return [...ids].filter((id) => Object.hasOwn(SPARK_SERIES, id));
  });
  const charts = $derived(charted.length > 0);
  $effect(() => {
    if (!live || !charts) return;
    return telemetry.watchHistory();
  });
  const history = $derived.by<ChartHistory | null>(() => {
    if (!charts) return null;
    if (!live) {
      return sample ? sampleHistory(charted, now, (id) => { const r = readSignal(sample ?? null, id); return r.t === 'number' ? r.v : null; }) : null;
    }
    const h = telemetry.history;
    if (!h || !Array.isArray(h.t_ms)) return null;
    const of = (id: string) => (h.series[SPARK_SERIES[id] as TelemetrySeriesKey] ?? []).map((v) => (v === null ? null : v * (CHART_SCALE[id] ?? 1)));
    return { t_ms: h.t_ms, series: Object.fromEntries(charted.map((id) => [id, of(id)])), gap_ms: h.interval_ms * 3 };
  });
  // The team parts: this window's teammates, read only while such a part is on the panel; the
  // designer's sample data draws made-up ones.
  const teamed = $derived.by(() => {
    let n = 0;
    for (const els of [panel.elements, ...Object.values(panel.shapes ?? {}).map((x) => x!.elements)]) walk(els, '', (e) => (TEAM_KINDS as readonly string[]).includes(e.kind) && n++);
    return n > 0;
  });
  $effect(() => {
    if (!live || !teamed) return;
    return team.hold();
  });
  const made: TeamFeed = { state: 'ok', team: SAMPLE_TEAM, at: 0 };
  const stale = $derived(live ? signals.stale : isStale(sample ?? null, sample ? sample.at_ms : null, sample?.at_ms ?? 0));
</script>

{#snippet button(e: ControlEl | LogbookEl, x: { values: TelemetrySignals | null; rule: RuleValues; now: number; pressable: boolean; preview: boolean; px: number; wide: number })}
  {#if e.kind === 'button'}
    <ButtonElement el={e} values={x.values} rule={x.rule} pressable={x.pressable} preview={x.preview} px={x.px} wide={x.wide} />
  {:else if e.kind === 'sounds'}
    <SoundsElement el={e} pressable={x.pressable} preview={x.preview} px={x.px} wide={x.wide} />
  {:else if e.kind === 'app_switch'}
    <AppSwitchElement el={e} pressable={x.pressable} preview={x.preview} px={x.px} wide={x.wide} />
  {:else if e.kind === 'logbook'}
    <LogbookElement el={e} now={x.now} sampled={live && !x.preview ? undefined : x.values !== null} names={!live || !(hidePc ?? !mainPlaces.on)} px={x.px} wide={x.wide} />
  {:else if e.kind === 'emotes'}
    <EmotesElement pressable={x.pressable} preview={x.preview} px={x.px} wide={x.wide} />
  {:else if e.kind === 'wheel_menu'}
    <WheelMenuElement el={e} values={x.values} rule={x.rule} pressable={x.pressable} preview={x.preview} px={x.px} wide={x.wide} />
  {:else if e.kind === 'map'}
    <MapElement el={e} pressable={x.pressable} preview={x.preview} px={x.px} wide={x.wide} />
  {:else}
    <ControlsElement el={e} values={x.values} rule={x.rule} now={x.now} pressable={x.pressable} preview={x.preview} px={x.px} wide={x.wide} />
  {/if}
{/snippet}

{#snippet press(e: DrawElement | LampItem, x: { rule: RuleValues; now: number; pressable: boolean; preview: boolean })}
  <PressKey el={e} {values} rule={x.rule} now={x.now} pressable={x.pressable} />
{/snippet}

{#snippet spark(e: import('@/lib/designer/panel').SparkEl, wrong: boolean)}
  <SparkElement el={e} {wrong} sampled={live ? undefined : history} />
{/snippet}

<PanelBody {panel} {look} {values} {rule} {now} {stale} {input} {context} {preview} {scale} {turn} {row} {button} {press} {spark} {history} team={live ? team.shown : made} teamNow={live ? team.now : 0} help={live ? team : null} class={klass} />
