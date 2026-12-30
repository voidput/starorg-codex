/**
 * The page scripts/render-motion.cjs films: it mounts one panel (or the stream overlay's parts),
 * pushes values into it on a timeline and measures every frame: where each fill's leading edge is,
 * a gauge's pip against its arc, a dial's needle, the jump view's phase and drawing, the running
 * animations, and every requestAnimationFrame callback of the app with the time it took (the
 * Svelte update it sets off included). Dev only, never built.
 */
import '../../src/app.css';
import '../../src/components/designer/designer.css';
import { flushSync, mount, unmount } from 'svelte';
import type { SignalWire } from '../../src/lib/contract/telemetry.ts';
import { SAMPLE_TEAM, type RelayTeam } from '../../src/lib/designer/team.ts';
import { addCard } from '../../src/lib/overlay/cards.ts';
import type { AlertData, BarData } from '../../src/lib/overlay/types.ts';
import Motion from './Motion.svelte';
import { live, type Spec } from './motionStore.svelte.ts';
import { sampleOf, type SampleName } from './samples.ts';

// ---- Every frame callback of the app, counted and timed (the harness uses `raw`).
const raw = window.requestAnimationFrame.bind(window);
const meter = { calls: 0, ms: 0, max: 0 };
window.requestAnimationFrame = (cb: FrameRequestCallback) =>
  raw((t) => {
    meter.calls++;
    const s = performance.now();
    try {
      cb(t);
      flushSync();
    } finally {
      const d = performance.now() - s;
      meter.ms += d;
      meter.max = Math.max(meter.max, d);
    }
  });

// ---- Page visibility, as the jump view reads it.
let hidden = false;
Object.defineProperty(document, 'visibilityState', { get: () => (hidden ? 'hidden' : 'visible') });
Object.defineProperty(document, 'hidden', { get: () => hidden });

let app: ReturnType<typeof mount> | null = null;

function setValues(patch: Record<string, SignalWire | null>): void {
  const v = live.values;
  if (!v) return;
  const values = { ...v.values };
  for (const [k, x] of Object.entries(patch)) {
    if (x === null) delete values[k];
    else values[k] = x;
  }
  live.values = { ...v, at_ms: Date.now(), values };
}

/** A teammate's row changed: `who` by name, fields of a member (hull, health, shield...). */
function setMember(who: string, patch: Record<string, unknown>): void {
  const t = (live.team?.team ?? SAMPLE_TEAM) as RelayTeam;
  live.team = { state: 'ok', at: Date.now(), team: { ...t, members: t.members.map((m) => (m.name === who ? { ...m, ...patch } : m)) } as RelayTeam };
}

let seq = 1;
type Step = { at: number; set?: Record<string, SignalWire | null>; member?: [string, Record<string, unknown>]; meters?: number[]; faces?: number[]; hit?: number; card?: Omit<AlertData, 'seq'>; clearCards?: boolean; hide?: boolean; scroll?: boolean; mark?: string };

function apply(s: Step): void {
  if (s.set) setValues(s.set);
  if (s.member) setMember(...s.member);
  if (s.meters) live.meters = live.meters.map((m, i) => ({ ...m, value: s.meters![i] ?? m.value }));
  if (s.faces) live.bar = { ...(live.bar ?? ({} as BarData)), shield_faces: s.faces, shield: s.faces.reduce((a, b) => a + b, 0) / s.faces.length };
  if (s.hit !== undefined) live.hits = live.hits.map((h, i) => (i === s.hit ? h + 1 : h));
  if (s.card) live.cards = addCard(live.cards, { ...s.card, seq: seq++ } as AlertData, Date.now());
  if (s.clearCards) live.cards = [];
  if (s.hide !== undefined) {
    hidden = s.hide;
    document.dispatchEvent(new Event('visibilitychange'));
  }
  if (s.scroll !== undefined) document.getElementById('stage')!.style.marginTop = s.scroll ? '4000px' : '0';
}

// ---- What a frame shows, measured.
const num = (s: string | null | undefined) => (s ? parseFloat(s) : NaN);
const r3 = (v: number) => Math.round(v * 1000) / 1000;
function angleOf(e: Element): number {
  const t = getComputedStyle(e).transform;
  if (!t || t === 'none') return 0;
  const m = new DOMMatrix(t);
  return Math.round((Math.atan2(m.b, m.a) * 180) / Math.PI * 10) / 10;
}
/** The leading edge of a bipolar bar's negative half, which grows away from the middle: its left, or its foot. */
function trailEdge(e: HTMLElement, track: Element, up: boolean): number {
  const r = e.getBoundingClientRect();
  const p = track.getBoundingClientRect();
  return r3(up ? (p.bottom - r.bottom) / p.height : (r.left - p.left) / p.width);
}
/** Which side its inset cap is on (box-shadow x, y): 1 where it is on the edge that moves. */
function capOnEdge(e: HTMLElement, neg: boolean, up: boolean): number {
  const m = /(-?[\d.]+)px (-?[\d.]+)px 0px(?: 0px)? inset/.exec(getComputedStyle(e).boxShadow);
  if (!m) return 0;
  const [x, y] = [parseFloat(m[1]!), parseFloat(m[2]!)];
  if (up) return (neg ? y < 0 : y > 0) && x === 0 ? 1 : 0;
  return (neg ? x > 0 : x < 0) && y === 0 ? 1 : 0;
}
/** A fill's leading edge as a share of its track (right, or up). */
function lead(e: HTMLElement, track: Element, up: boolean): number {
  const r = e.getBoundingClientRect();
  const p = track.getBoundingClientRect();
  return r3(up ? (p.bottom - r.top) / p.height : (r.right - p.left) / p.width);
}

let ids = 0;
function probe() {
  const out: Record<string, unknown> = {};
  const fills: Record<string, number> = {};
  let k = 0;
  for (const e of document.querySelectorAll<HTMLElement>('.cp-bar .cp-fill, .cp-progress .cp-fill, .cp-col-fill, .cp-row-track > span, .cp-tm-fill, .cp-tm-cap, .ovg-mfill, .ovg-mcap')) {
    const up = e.matches('.cp-col-fill, .cp-bar[data-dir="up"] .cp-fill');
    const track = e.closest('.cp-track, .cp-progress-track, .cp-col-track, .cp-row-track, .cp-tm-track, .ovg-mwrap')!;
    // Named once for good: the same element keeps its name when others come and go.
    e.dataset.mid ??= String(ids++);
    k++;
    const half = e.closest<HTMLElement>('.cp-fill-half')?.dataset.side;
    const name = `${e.dataset.mid}:${e.className.split(' ').filter((c) => c !== 'cp-fill' || e.classList.length === 1).join('.') || 'row'}${half ? `.bipolar-${half}` : ''}${up ? '^' : ''}`;
    if (half) {
      fills[name] = half === 'neg' ? trailEdge(e, track, up) : lead(e, track, up);
      fills[`${name}|capside`] = capOnEdge(e, half === 'neg', up);
      continue;
    }
    if (e.classList.contains('cp-tm-fill')) {
      const m = /inset\(\S+ ([\d.]+)(px|%)/.exec(getComputedStyle(e).clipPath);
      fills[name] = m ? r3(1 - (m[2] === '%' ? parseFloat(m[1]!) / 100 : parseFloat(m[1]!) / track.getBoundingClientRect().width)) : 1;
    } else fills[name] = lead(e, e.classList.contains('ovg-mcap') || e.classList.contains('ovg-mfill') ? e.closest('.ovg-mwrap')!.querySelector('.ovg-mbar')! : track, up);
    // The cap: its width, never stretched.
    const cap = getComputedStyle(e, e.classList.contains('ovg-mcap') ? '::before' : '::after');
    if (!e.classList.contains('ovg-mfill') && cap.content !== 'none' && cap.content !== 'normal') fills[`${name}|cap`] = up ? num(cap.height) : num(cap.width);
  }
  // A cap that is a layer of its own (team bar, overlay meter): how far it is from its fill's edge.
  for (const cap of document.querySelectorAll<HTMLElement>('.cp-tm-cap, .ovg-mcap')) {
    const fill = cap.closest('.cp-tm-track, .ovg-mwrap')!.querySelector<HTMLElement>('.cp-tm-fill, .ovg-mfill');
    const key = (e: HTMLElement) => Object.keys(fills).find((n) => n.startsWith(`${e.dataset.mid}:`) && !n.includes('|'));
    const [a, b] = [fill && key(fill), key(cap)];
    if (a && b) fills[`${b}|off`] = r3(fills[b]! - fills[a]!);
  }
  if (k) out.fills = fills;
  const gauges = [...document.querySelectorAll('.cp-gauge')].map((g) => {
    const pip = g.querySelector('.cp-gauge-pip');
    const arc = g.querySelector<SVGPathElement>('.cp-gauge-fill');
    return { pip: pip ? angleOf(pip) : null, arc: arc ? r3((100 - num(getComputedStyle(arc).strokeDashoffset)) / 100) : null };
  });
  if (gauges.length) out.gauges = gauges;
  // The part a hit took ("Flash on a hit"), without its glow: how strongly each is drawn.
  const lost = [...document.querySelectorAll('.cp-lost, .cp-lost-arc:not([data-glow])')].map((e) => Number(getComputedStyle(e).opacity));
  if (lost.length) out.lost = lost;
  const needles = [...document.querySelectorAll('.cp-needle')].map(angleOf);
  if (needles.length) out.needles = needles;
  const j = document.querySelector<HTMLElement>('.cp-jump');
  if (j) {
    const lines = [...j.querySelectorAll<SVGPathElement>('.cp-jump-still .cp-jump-line')];
    const dot = j.querySelector('.cp-jump-still .cp-jump-dot');
    const ring = j.querySelector('.cp-jump-tunnel > g');
    const marker = j.querySelector('.cp-jump-marker');
    out.jump = {
      phase: j.dataset.phase,
      head: j.querySelector('.cp-jump-head')?.textContent,
      // Each run's drawn share, added up: 1 a run (a shape of several runs counts past 1).
      drawn: r3(lines.reduce((s, l) => s + (l.getAttribute('stroke-dasharray') ? num(l.getAttribute('stroke-dasharray')!.split(' ')[0]) / 1000 : 1), 0)),
      dot: dot ? [num(dot.getAttribute('cx')), num(dot.getAttribute('cy'))] : null,
      engage: j.querySelectorAll('svg > .cp-jump-dot').length,
      spark: num(j.querySelector('.cp-jump-spark')?.getAttribute('opacity')) || 0,
      tunnel: num(j.querySelector('.cp-jump-tunnel')?.getAttribute('opacity')),
      ring: ring?.getAttribute('transform') ?? null,
      marker: marker?.getAttribute('transform') ?? null,
      flare: j.querySelectorAll('.cp-jump-flare').length,
    };
  }
  const anims = document.getAnimations().filter((a) => a.playState === 'running');
  out.anims = anims.map((a) => {
    const t = (a.effect as KeyframeEffect | null)?.target as Element | null;
    const pseudo = (a.effect as KeyframeEffect | null)?.pseudoElement ?? '';
    const name = (a as CSSAnimation).animationName ?? (a as CSSTransition).transitionProperty ?? 'js';
    const it = a.effect?.getComputedTiming().iterations;
    return `${name}@${(t?.getAttribute('class') ?? t?.tagName ?? '?').split(' ')[0]}${pseudo}${it === Infinity ? ' INFINITE' : ''}`;
  });
  return out;
}

Object.assign(window, {
  /** Draw `spec` with `sample`'s values (and `patch` over them). */
  mountStage: async (spec: Spec, sample: SampleName | null, patch: Record<string, SignalWire> = {}, extra: { meters?: typeof live.meters; faces?: number[]; team?: boolean } = {}) => {
    if (app) await unmount(app);
    if (spec.kind === 'overlay') await import('../../src/overlay.css');
    const s = sample ? sampleOf(sample, Date.now()) : { values: null };
    live.values = s.values ? { ...s.values, at_ms: Date.now(), values: { ...s.values.values, ...patch } } : null;
    live.team = extra.team ? { state: 'ok', team: SAMPLE_TEAM, at: Date.now() } : undefined;
    live.meters = extra.meters ?? [];
    live.bar = extra.faces ? ({ shield_faces: extra.faces, shield: extra.faces.reduce((a, b) => a + b, 0) / extra.faces.length } as BarData) : null;
    live.hits = (extra.faces ?? []).map(() => 0);
    live.cards = [];
    hidden = false;
    const target = document.getElementById('stage')!;
    target.style.marginTop = '0';
    target.textContent = '';
    app = mount(Motion, { target, props: { spec } });
    await document.fonts.ready;
    for (let i = 0; i < 4; i++) await new Promise((r) => raw(r));
    const box = target.firstElementChild!.getBoundingClientRect();
    return { w: Math.ceil(box.width), h: Math.ceil(box.height) };
  },
  /** Play `steps` (ms from now) and measure each frame until `until` ms; resolves with the frames. */
  runTimeline: (steps: Step[], until: number) =>
    new Promise((done) => {
      const t0 = performance.now();
      const epoch = Date.now();
      const frames: unknown[] = [];
      const marks: { at: number; mark: string }[] = [];
      for (const s of steps)
        setTimeout(() => {
          apply(s);
          marks.push({ at: Math.round(performance.now() - t0), mark: s.mark ?? '' });
        }, s.at);
      const each = () => {
        const t = performance.now() - t0;
        frames.push({ t: Math.round(t), calls: meter.calls, ms: Math.round(meter.ms * 100) / 100, ...probe() });
        if (t < until) raw(each);
        else done({ epoch, frames, marks, max: Math.round(meter.max * 100) / 100 });
      };
      raw(each);
    }),
  meter,
  ready: true,
});
