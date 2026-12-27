/**
 * The in-browser mock of the hangar and zone timers (Rust: contract/timers.rs over
 * starorg_core::timers). A short port of the cycle maths, so the page counts down in `npm run dev`;
 * the presets and alert kinds come from the Rust sample. The mock gives no alerts.
 */
import type { CountdownView, TimerAlertSwitches, TimerLight, TimersChange, TimersView, TimingSource } from './timers';

const MIN = 60_000;
/** starorg_core::timers::BUILT_IN and the patch it was read on. */
const OPENED = 1_789_585_505_639;
const OPEN = 3_900_123;
const CLOSED = 7_200_227;
const LEN = OPEN + CLOSED;
const PATCH = '4.10.1';
const READ_MS = 1_790_121_600_000;
const MAX_OFFSET_S = (65 * MIN + 120 * MIN) / 2000;
const LIGHTS = 5;
const OPEN_STEP = 12 * MIN;
const OPEN_LIT_END = 60 * MIN;
const CLOSED_START = 65 * MIN;
const CLOSED_STEP = 24 * MIN;
const CLOSED_END = CLOSED_START + CLOSED_STEP * LIGHTS;
const VAULT_OPEN = MIN;
const VAULT_CYCLE = 21 * MIN;

const mod = (a: number, n: number) => ((a % n) + n) % n;

function lightsAt(into: number): TimerLight[] {
  const first = (n: number, a: TimerLight, b: TimerLight) => Array.from({ length: LIGHTS }, (_, i) => (i < n ? a : b));
  if (into < OPEN_LIT_END) return first(LIGHTS - Math.floor(into / OPEN_STEP), 'green', 'off');
  if (into >= CLOSED_START && into < CLOSED_END) return first(Math.floor((into - CLOSED_START) / CLOSED_STEP), 'green', 'red');
  return first(0, 'off', 'off');
}

/** The hangars at `now` (starorg_core::timers::hangar_at); exported for the test that checks it against the Rust sample. */
export function hangarAt(offsetS: number, now: number) {
  const into = mod(now + offsetS * 1000 - OPENED, LEN);
  const open = into < OPEN;
  const lights = lightsAt(into);
  const left = (open ? OPEN : LEN) - into;
  const marks = [1, 2, 3, 4, 5].map((k) => OPEN_STEP * k).concat([CLOSED_START], [1, 2, 3, 4, 5].map((k) => CLOSED_START + CLOSED_STEP * k), [LEN]);
  const all = [...marks, ...marks.map((m) => m + LEN)];
  const lightChanges = lights.map((l, i) => {
    const m = all.find((m) => m > into && lightsAt(m % LEN)[i] !== l);
    return m === undefined ? now + left : now + m - into;
  });
  return { open, changes: now + left, lights, lightChanges };
}

function offsetFor(opened: boolean, now: number): number {
  const into = mod(now - OPENED, LEN);
  let x = (opened ? 0 : OPEN) - into;
  if (2 * x < -LEN) x += LEN;
  else if (2 * x > LEN) x -= LEN;
  return Math.floor((x + 500) / 1000);
}

interface State {
  correction: { source: TimingSource; offset_s: number; set_at_ms: number } | null;
  running: Record<string, number>;
  custom: { id: string; name: string; minutes: number }[];
  vault: number | null;
  alerts: TimerAlertSwitches;
}

export function createTimersMock(sample: TimersView, fail: (code: 'invalid', msg: string) => never) {
  const presets = sample.countdowns.filter((c) => !c.own).map((c) => ({ ...c, ends_at_ms: null }));
  const st: State = { correction: null, running: {}, custom: [], vault: null, alerts: { ...sample.alerts } };
  const listeners = new Set<() => void>();

  function view(now = Date.now()): TimersView {
    const offset = st.correction?.offset_s ?? 0;
    const h = hangarAt(offset, now);
    const countdowns: CountdownView[] = [...presets, ...st.custom.map((c) => ({ ...c, implodes: false, own: true, ends_at_ms: null }))].map((c) => ({ ...c, ends_at_ms: st.running[c.id] ?? null }));
    const vault = st.vault === null ? null : (() => {
      const into = mod(now - st.vault!, VAULT_CYCLE);
      const open = into < VAULT_OPEN;
      return { open, changes: now + (open ? VAULT_OPEN : VAULT_CYCLE) - into };
    })();
    const next = [...h.lightChanges, h.changes, ...(vault ? [vault.changes] : []), ...countdowns.flatMap((c) => (c.ends_at_ms === null ? [] : [c.ends_at_ms]))].filter((t) => t > now);
    return {
      now_ms: now,
      refresh_at_ms: next.length ? Math.min(...next) : h.changes,
      hangar: {
        open: h.open,
        changes_at_ms: h.changes,
        lights: h.lights,
        light_changes_at_ms: h.lightChanges,
        timing: { source: st.correction?.source ?? 'built_in', patch: PATCH, values_ms: READ_MS, offset_s: offset, set_at_ms: st.correction?.set_at_ms ?? null, open_ms: OPEN, closed_ms: CLOSED },
      },
      countdowns,
      vault: { opened_ms: st.vault, open: vault?.open ?? null, changes_at_ms: vault?.changes ?? null },
      alerts: { ...st.alerts },
      alert_kinds: sample.alert_kinds.map((k) => ({ ...k })),
      max_own: sample.max_own,
      readable: true,
      damaged: false,
    };
  }

  const known = (id: string) => presets.some((p) => p.id === id) || st.custom.some((c) => c.id === id);

  function change(req: TimersChange): TimersView {
    const now = Date.now();
    switch (req.do) {
      case 'just_opened':
      case 'just_closed':
        st.correction = { source: req.do, offset_s: offsetFor(req.do === 'just_opened', now), set_at_ms: now };
        break;
      case 'offset':
        if (Math.abs(req.seconds) > MAX_OFFSET_S) fail('invalid', `The offset is ${MAX_OFFSET_S} seconds at most.`);
        st.correction = { source: 'offset', offset_s: req.seconds, set_at_ms: now };
        break;
      case 'built_in':
        st.correction = null;
        break;
      case 'start': {
        const c = view(now).countdowns.find((x) => x.id === req.id);
        if (!c) fail('invalid', `There is no countdown ${req.id}.`);
        st.running[req.id] = now + c!.minutes * MIN;
        break;
      }
      case 'stop':
        delete st.running[req.id];
        break;
      case 'add': {
        const name = req.name.split(/\s+/).filter(Boolean).join(' ');
        if (!name) fail('invalid', 'Give the countdown a name.');
        if (name.length > 40) fail('invalid', 'A name is 40 characters at most.');
        if (!(req.minutes >= 1 && req.minutes <= 600)) fail('invalid', 'A countdown is 1 to 600 minutes long.');
        if (st.custom.length >= sample.max_own) fail('invalid', `At most ${sample.max_own} countdowns of your own.`);
        let n = 1;
        while (known(`own-${n}`)) n++;
        st.custom.push({ id: `own-${n}`, name, minutes: req.minutes });
        st.running[`own-${n}`] = now + req.minutes * MIN;
        break;
      }
      case 'remove':
        st.custom = st.custom.filter((c) => c.id !== req.id);
        if (!known(req.id)) delete st.running[req.id];
        break;
      case 'vault_opened':
        st.vault = now;
        break;
      case 'vault_clear':
        st.vault = null;
        break;
      case 'alerts': {
        const a = req.alerts;
        if (!(a.opening_lead_min >= 1 && a.opening_lead_min <= 60 && a.closing_lead_min >= 1 && a.closing_lead_min <= 30)) fail('invalid', 'Warn 1 to 60 minutes before the doors open and 1 to 30 before they close.');
        st.alerts = { ...a };
        break;
      }
    }
    for (const l of listeners) l();
    return view(now);
  }

  return {
    handlers: {
      timers_get: () => view(),
      timers_change: ({ req }: { req: TimersChange }) => change(req),
    },
    onChange(cb: () => void): () => void {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  };
}
