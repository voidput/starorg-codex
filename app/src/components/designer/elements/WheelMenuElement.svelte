<script lang="ts">
  /**
   * The wheel menu (docs/plans/specs/cockpit-controls.md, lib/designer/wheelMenu.ts): a wheel whose
   * slices are a game action, a page of the design, the overview or Back, or a group with a ring of
   * its own. The hub says what the slice under the finger does; below the first ring it goes back.
   *
   * - A game action is ControlKey's at every level: the same gate, question and hold as any key. A
   *   slide from the hub presses that same key, so it can do no more than a tap; a slice that has to
   *   be held says so instead. A slide that ends on a group opens it and sends nothing.
   * - Pages, groups and "More" send nothing to the game: they work on a view-only screen too, and on
   *   a paired device they move that device alone.
   * - A ring that has just opened takes no press for a moment: the second tap of a double tap would
   *   land on a slice the player has not read yet.
   * - It closes to the first ring after CLOSE_MS without a press, and when the page changes; never
   *   under someone who is in it by keys or a screen reader.
   * - `cockpit-wheel-try` (the editor): a preview whose groups open; nothing else does anything.
   */
  import { getContext, tick, untrack } from 'svelte';
  import type { PageSlice, Slice, WheelMenuEl } from '@/lib/designer/panel';
  import { isAction, isGroup, menuLayout, menuName, SAMPLE_PAGES, placedAt, ringAt, sliceIcon, withPages, type MenuCell, type MenuPage } from '@/lib/designer/wheelMenu';
  import { WHEEL_CORNERS, wheelHit, wheelStep, wheelWord, type WheelSector } from '@/lib/designer/wheel';
  import { FACE_STACK } from '@/lib/designer/look';
  import { blockedBy, pageTarget, pagesTarget, pressLine, unreadable, type KeyFaceView, type PageNav, type PageTarget } from '@/lib/designer/keys';
  import { evalRule, type RuleValues } from '@/lib/designer/rules';
  import { keyWord, whyMissing } from '@/lib/designer/values';
  import { SLOP_PX } from '@/lib/cockpit/hold';
  import { controls } from '@/lib/stores/controls.svelte';
  import { humanName } from '@/lib/telemetry';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import ControlKey from './ControlKey.svelte';
  import KeyFace from './KeyFace.svelte';
  import KeyStill from './KeyStill.svelte';
  import PanelIcon from './PanelIcon.svelte';
  import '../controls.css';
  import './wheelMenu.css';

  const CLOSE_MS = 8000;
  const FRESH_MS = 300;
  const SAID_MS = 4000;

  let { el, values, rule, pressable, preview = false, px = 15, wide = 1 }: { el: WheelMenuEl; values: TelemetrySignals | null; rule: RuleValues; pressable: boolean; preview?: boolean; px?: number; wide?: number } = $props();

  let w = $state(0);
  let h = $state(0);
  let box = $state<HTMLDivElement | null>(null);
  const live = $derived(pressable && !preview);
  const trying = getContext<boolean | undefined>('cockpit-wheel-try') === true;
  /** Its groups open, and "More" goes on. */
  const opens = $derived(!preview || trying);
  const nav = getContext<(() => PageNav) | undefined>('cockpit-pages');
  const shut = $derived(blockedBy(el.enabled, rule));

  // ---- Where it is --------------------------------------------------------------------------------
  let path = $state.raw<readonly number[]>([]);
  let more = $state(0);
  /** Its slices with the pages of the design among them (a picture has a few of its own). */
  /** The pages by what a slice needs of them: a page turned is no new list, and lays nothing out anew. */
  const pageKey = $derived(JSON.stringify((nav?.().pages ?? (preview ? SAMPLE_PAGES : [])).map((p: MenuPage) => ({ id: p.id, name: p.name, parent: p.parent, shared: p.shared }))));
  const slices = $derived(withPages(el.items, JSON.parse(pageKey) as MenuPage[]));
  const ring = $derived(ringAt(slices, path));
  const inside = $derived(ring.path.length > 0);
  const title = $derived(ring.group?.label ?? el.label ?? '');
  const names = $derived(ring.items.map(menuName));
  const lay = $derived(w > 0 && h > 0 ? menuLayout(names, w, h, { wide, label: !!title, inside, page: more }) : null);
  const form = $derived(lay?.form ?? null);
  const round = $derived(form?.form === 'ring' ? form : null);

  const lost = $derived(unreadable(ring.items.flatMap((s) => (isAction(s) && s.when ? [s.when] : [])), values));
  const gone = $derived(lost?.t === 'no_ship' || lost?.t === 'na');

  interface Key {
    cell: MenuCell;
    face: KeyFaceView;
    /** What the hub says of it: its name, its state or kind, "Press: ..." where the name is not the action's. */
    word: string;
    press: string;
    lit: boolean;
    action: string | null;
    spoken: string;
    group: boolean;
    here: boolean;
    reason: string | null;
  }
  const here = $derived(nav?.().current);
  /** A page with pages under it, one of them the page shown: lit as its tab is. */
  const leads = (s: Slice): boolean => isGroup(s) && placedAt(s.items[0]!) !== undefined && s.items.some((x) => placedAt(x) === here);
  function targetOf(s: PageSlice): PageTarget {
    const n = nav?.() ?? null;
    if (!('page' in s)) return pagesTarget({ go: s.go === 'back' ? 'back' : 'overview', label: s.label }, n);
    const at = placedAt(s);
    return at === undefined ? pageTarget({ go: 'named', page: s.page, label: s.label }, n) : { index: at, label: s.label, on: at === here, reason: null };
  }
  const keys = $derived.by((): Key[] =>
    (lay?.cells ?? []).map((cell): Key => {
      const plain = { cell, press: '', lit: false, action: null, group: false, here: false, reason: null };
      if (cell.t === 'back') return { ...plain, face: { look: 'plain', tone: null, label: 'Back', word: '', icon: 'arrow-left' }, word: '', spoken: `Back from ${title}` };
      if (cell.t === 'more') return { ...plain, face: { look: 'plain', tone: null, label: 'More', word: '', note: `${lay!.page + 1} / ${lay!.pages}`, icon: 'chevron-right' }, word: `${lay!.page + 1} / ${lay!.pages}`, spoken: `More slices, ${lay!.page + 1} of ${lay!.pages}` };
      const s = ring.items[cell.i]!;
      const icon = sliceIcon(s);
      if (isAction(s)) {
        const lit = !lost && !!s.when && evalRule(s.when, rule);
        const named = form?.names !== false;
        return {
          ...plain,
          face: { look: lost && s.when ? (gone ? 'unknown' : 'plain') : lit ? 'on' : s.when ? 'off' : 'plain', tone: null, label: named ? s.label : '', word: lit ? wheelWord(named) : '', icon },
          word: lost && s.when ? keyWord(lost) : lit ? 'ACTIVE' : s.when ? 'OFF' : '',
          press: pressLine(s.label, humanName(s.action)),
          lit,
          action: s.action,
          spoken: named ? '' : [s.label, lit ? 'ACTIVE' : ''].filter(Boolean).join(' '),
          reason: gone && s.when && lost ? whyMissing(lost) : null,
        };
      }
      if (isGroup(s)) return { ...plain, face: { look: leads(s) ? 'on' : 'plain', tone: null, label: s.label, word: '', note: `Opens ${s.items.length}`, icon }, word: `OPENS ${s.items.length}`, spoken: `${s.label}, opens ${s.items.length}`, group: true };
      const t = targetOf(s);
      const reason = preview && !nav ? null : t.reason;
      return { ...plain, face: { look: t.on ? 'on' : 'plain', tone: null, label: s.label, word: t.on ? ('page' in s ? 'HERE' : 'OPEN') : '', icon }, word: reason ?? (t.on ? 'HERE' : 'PAGE'), lit: t.on, spoken: '', here: t.on && 'page' in s, reason };
    }),
  );
  /** Every name of a ring one size: sized as if it were the longest. */
  const longest = $derived(form?.names === false ? undefined : keys.reduce((a, k) => (k.face.label.length > a.length ? k.face.label : a), ''));

  // ---- What the hub says ----------------------------------------------------------------------------
  let pointed = $state<number | null>(null);
  let focused = $state<number | null>(null);
  let pressed = $state<number | null>(null);
  let slide = $state.raw<{ id: number; touch: boolean; on: string; x: number; y: number; far: boolean; over: number | null; to: [number, number] } | null>(null);
  /** The last slide ended on a slice that has to be held. */
  let holdIt = $state<string | null>(null);
  let saidTimer: ReturnType<typeof setTimeout> | null = null;
  function say(i: number | null, words: string | null = null) {
    pressed = i;
    holdIt = words;
    if (saidTimer) clearTimeout(saidTimer);
    saidTimer = setTimeout(() => {
      pressed = null;
      holdIt = null;
    }, SAID_MS);
  }
  const told = $derived.by(() => {
    const i = slide?.far ? slide.over : (pointed ?? focused ?? pressed);
    return i !== null && i < keys.length ? i : null;
  });
  const hub = $derived.by(() => {
    if (holdIt) return { key: 'hold', main: '', word: '', press: holdIt, lit: false };
    const k = told !== null ? keys[told] : null;
    if (k) return { key: `k${told}`, main: k.cell.t === 'slice' ? ring.items[k.cell.i]!.label : k.face.label, word: k.word, press: k.press, lit: k.lit };
    if (slide?.far) return { key: 'none', main: '', word: 'CANCEL', press: '', lit: false };
    if (inside) return { key: 'back', main: '', word: 'BACK', press: '', lit: false };
    const on = keys.filter((x) => x.lit && x.action).length;
    return { key: `n${on}`, main: on ? String(on) : '', word: on ? 'ACTIVE' : '', press: '', lit: on > 0 };
  });
  /** The hub's type: 11 px at least in the square inside its circle, or left out; what a press sends goes first. */
  const type = $derived.by(() => {
    const side = round ? round.hub * Math.SQRT2 - 6 : 0;
    const face = lay?.wide ?? 1;
    const longWord = (t: string) => Math.max(1, ...t.split(' ').map((x) => x.length));
    const fitTo = (t: string, want: number, em: number) => {
      const v = t ? Math.min(want, side / (longWord(t) * em * face)) : 0;
      return v >= 11 ? v : 0;
    };
    const lines = (t: string, size: number, em: number) => (size ? Math.min(3, Math.ceil((t.length * em * size * face) / Math.max(1, side))) * size * 1.2 : 0);
    const small = Math.max(11, Math.min(px * 0.9, side * 0.15));
    const main = fitTo(hub.main, Math.max(11, Math.min(px * 1.5, side * (hub.main.length <= 3 ? 0.42 : 0.22))), 0.68);
    const word = fitTo(hub.word, small, 0.8);
    const press = fitTo(hub.press, 11, 0.7);
    const name = fitTo(title, hub.main || hub.word ? small : Math.max(11, Math.min(px * 1.3, side * 0.22)), 0.75);
    const icon = inside ? Math.min(22, Math.max(12, side * 0.24)) : 0;
    const high = (o: { name: number; main: number; word: number; press: number; icon: number }) => lines(title, o.name, 0.75) + lines(hub.main, o.main, 0.68) + lines(hub.word, o.word, 0.8) + lines(hub.press, o.press, 0.7) + o.icon * 1.1;
    const all = { name: told === null ? name : 0, main, word, press, icon };
    const tries = [all, { ...all, name: 0 }, { ...all, name: 0, word: hub.press || hub.main ? 0 : word }, { ...all, name: 0, main: 0 }, { ...all, name: 0, main: 0, word: 0 }];
    return { side, ...(tries.find((o) => high(o) <= side) ?? { name: 0, main: 0, word: 0, press: 0, icon: icon || 0 }) };
  });

  // ---- Moving between rings ---------------------------------------------------------------------------
  /** When the ring drawn now came: `FRESH_MS` after it a press may land. Not a state: nothing draws it. */
  let since = -Infinity;
  /** A ring has come since it was drawn: from then on the first one is announced too. */
  let moved = $state(false);
  const slots = () => [...(box?.querySelectorAll<HTMLElement>('[data-wheel-key]') ?? [])];
  const buttonOf = (i: number) => slots()[i]?.querySelector<HTMLElement>('button') ?? null;

  async function show(to: readonly number[], page = 0, at: 'first' | 'more' | number = 'first') {
    const had = !!box?.contains(document.activeElement);
    cancelSlide();
    moved = true;
    const byKeys = had && !!document.activeElement?.matches(':focus-visible');
    path = to;
    more = page;
    pointed = null;
    pressed = null;
    since = performance.now();
    if (!had) return;
    // The key that had the focus is gone: it goes on in the ring that came, never back to the page.
    await tick();
    const i = at === 'more' ? keys.findIndex((k) => k.cell.t === 'more') : at === 'first' ? keys.findIndex((k) => k.cell.t !== 'back') : keys.findIndex((k) => k.cell.t === 'slice' && k.cell.i === at);
    (buttonOf(Math.max(0, i)) ?? box?.querySelector<HTMLElement>('button'))?.focus({ preventScroll: true, focusVisible: byKeys } as FocusOptions);
  }
  function back() {
    if (!inside) return;
    const from = ring.path[ring.path.length - 1]!;
    // The page of "More" the group stands on, so it is there to go on from.
    const up = ring.path.slice(0, -1);
    void show(up, pageOf(up, from), from);
  }
  function pageOf(up: readonly number[], i: number): number {
    if (!(w > 0 && h > 0)) return 0;
    const r = ringAt(slices, up);
    const o = { wide, label: !!(r.group?.label ?? el.label), inside: up.length > 0 };
    return Math.floor(i / menuLayout(r.items.map(menuName), w, h, o).per);
  }
  const home = () => {
    if (path.length || more) void show([]);
  };

  /** What a slice that is no game action does. */
  function act(k: Key) {
    if (!opens) return;
    if (k.cell.t === 'back') return back();
    if (k.cell.t === 'more') return void show(ring.path, (lay!.page + 1) % lay!.pages, 'more');
    const s = ring.items[k.cell.i]!;
    if (isGroup(s)) return void show([...ring.path, k.cell.i]);
    const n = nav?.();
    if (isAction(s) || preview || !n || k.reason !== null) return;
    if ('go' in s) {
      // `pages` stands for itself only where a design has none: the overview then.
      (s.go === 'back' ? n.back : n.overview)?.();
      home();
      return;
    }
    const t = targetOf(s);
    if (t.index !== null) n.go(t.index);
    home();
  }

  // Closes by itself. A finger down, a slide or an open question keeps it, and so does the focus of
  // someone who came by keys or a screen reader: the ring would go from under them.
  let held = false;
  let byHand = true;
  const busy = () => held || !!slide || controls.confirmOpen || (!!box?.contains(document.activeElement) && (!byHand || !!document.activeElement?.matches(':focus-visible')));
  let rest: ReturnType<typeof setTimeout> | null = null;
  function wake() {
    if (rest) clearTimeout(rest);
    rest = null;
    if (path.length || more) rest = setTimeout(() => (busy() ? wake() : home()), CLOSE_MS);
  }
  $effect(() => {
    void [path, more];
    untrack(wake);
  });
  $effect(() => () => {
    if (rest) clearTimeout(rest);
    if (saidTimer) clearTimeout(saidTimer);
  });
  const onPage = $derived(nav?.().current ?? -1);
  let was = untrack(() => onPage);
  $effect(() => {
    const now = onPage;
    if (now === was) return;
    was = now;
    untrack(cancelSlide);
    untrack(home);
  });

  // ---- Presses ------------------------------------------------------------------------------------------
  const keyOf = (e: Event): number | null => {
    const s = e.target instanceof Element ? e.target.closest<HTMLElement>('[data-wheel-key]') : null;
    return s ? Number(s.dataset.i) : null;
  };
  /** This press began on a ring that had just come: its click goes nowhere. */
  let early = false;
  function downAny() {
    held = true;
    byHand = true;
    early = performance.now() - since < FRESH_MS;
    holdIt = null;
    wake();
  }
  /** The same for an engine with touch events only: the finger's start counts, not its lift. */
  function touchAny(e: TouchEvent) {
    if (e.touches.length !== 1) return;
    byHand = true;
    early = performance.now() - since < FRESH_MS;
  }
  /** The click `end` makes for a slide: looked at already. */
  let bySlide = false;
  const fresh = () => performance.now() - since < FRESH_MS;
  function clickAny(e: MouseEvent) {
    if (!bySlide && e.detail === 0) byHand = false;
    // A key or a screen reader (`detail` 0) has no start to look at, but no more time to read either.
    if (!bySlide && (fresh() || (early && e.detail !== 0))) {
      e.stopPropagation();
      e.preventDefault();
      return;
    }
    const i = keyOf(e);
    if (i !== null) say(i);
    wake();
  }
  function keyDown(e: KeyboardEvent) {
    byHand = false;
    wake();
    // Before the key itself sees it: a held key goes down there, with no click.
    if ((e.key === 'Enter' || e.key === ' ') && fresh()) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if ((e.key === 'Escape' || e.key === 'Backspace') && inside) {
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) back();
      return;
    }
    const list = slots().flatMap((s) => s.querySelector<HTMLElement>('button') ?? []);
    const at = list.findIndex((k) => k === document.activeElement);
    const inHub = at < 0 && !!document.activeElement?.closest('.cp-wm-hub');
    const next = wheelStep(Math.max(0, at), list.length, e.key);
    if (next === null || (at < 0 && !inHub)) return;
    e.preventDefault();
    list[inHub ? 0 : next]?.focus();
  }
  /** A held Enter is one press. */
  const once = (e: KeyboardEvent) => e.repeat && (e.key === 'Enter' || e.key === ' ') && e.preventDefault();

  /** How far the finger is from the middle. */
  const reach = $derived(slide && round ? Math.hypot(slide.to[0] - round.cx, slide.to[1] - round.cy) : 0);

  // ---- A slide from the hub ------------------------------------------------------------------------------
  const slides = $derived(!!el.drag && opens && !!round);
  /** The slide that has just ended had left the hub: the click after it is no press of Back. */
  let slid = -Infinity;
  /** The ring and the page a slide lies on: what it ends on must be what the player set out over. */
  const where = () => `${ring.path.join('.')}|${lay?.page ?? 0}|${onPage}|${keys.length}`;
  function begin(id: number, touch: boolean, x: number, y: number) {
    slide = { id, touch, on: where(), x, y, far: false, over: null, to: [0, 0] };
  }
  /** Gives a slide up: it presses nothing, and its finger, still down, neither clicks nor swipes the page. */
  function cancelSlide() {
    const s = slide;
    if (!s) return;
    slide = null;
    held = false;
    early = true;
    if (s.touch) return;
    const done = (e: PointerEvent) => {
      if (e.pointerId !== s.id) return;
      if (e.type === 'pointerup') e.preventDefault();
      off();
    };
    const off = () => {
      for (const k of ['pointerup', 'pointercancel', 'pointerdown'] as const) window.removeEventListener(k, done, true);
    };
    for (const k of ['pointerup', 'pointercancel', 'pointerdown'] as const) window.addEventListener(k, done, true);
  }
  const sliding = $derived(slide !== null);
  $effect(() => {
    if (!sliding) return;
    const hidden = () => document.visibilityState !== 'visible' && cancelSlide();
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || !slide) return;
      e.preventDefault();
      e.stopPropagation();
      cancelSlide();
    };
    const second = (e: TouchEvent) => e.touches.length > 1 && cancelSlide();
    window.addEventListener('blur', cancelSlide);
    window.addEventListener('keydown', key, true);
    window.addEventListener('touchstart', second, { capture: true, passive: true });
    document.addEventListener('visibilitychange', hidden);
    return () => {
      window.removeEventListener('blur', cancelSlide);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('touchstart', second, true);
      document.removeEventListener('visibilitychange', hidden);
    };
  });
  // Taken off the page mid-slide.
  $effect(() => () => cancelSlide());
  /** WebKit may tell of a lost capture before the release it belongs to: a turn later, the slide is still there only if none came. */
  function hubLost(e: PointerEvent) {
    const on = slide?.on;
    setTimeout(() => slide && !slide.touch && slide.id === e.pointerId && slide.on === on && cancelSlide(), 0);
  }
  function moveTo(x: number, y: number) {
    if (!slide || !box || !round) return;
    const b = box.getBoundingClientRect();
    const k = b.width / Math.max(1, w);
    const to: [number, number] = [(x - b.left) / k, (y - b.top) / k];
    const hit = wheelHit(keys.length, w, h, to[0], to[1]);
    slide = { ...slide, far: slide.far || Math.hypot(x - slide.x, y - slide.y) > SLOP_PX, over: hit !== null && hit < keys.length ? hit : null, to };
  }
  function end() {
    if (slide && slide.on !== where()) return cancelSlide();
    const s = slide;
    slide = null;
    if (!s?.far) return;
    slid = performance.now();
    wake();
    const k = s.over === null ? null : keys[s.over];
    if (!k) return;
    if (!k.action) return act(k);
    const b = buttonOf(s.over!);
    // A picture of a key (view only, the editor): nothing to press.
    if (!b) return;
    if (b.dataset.hold !== undefined) return say(s.over, 'Hold it to press');
    say(s.over);
    // The key's own press, as Enter on it: its rule, the gate and the question for a dangerous one all stand.
    bySlide = true;
    b.click();
    bySlide = false;
  }
  function hubDown(e: PointerEvent) {
    if (!slides || !e.isPrimary || e.button !== 0 || fresh()) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    begin(e.pointerId, false, e.clientX, e.clientY);
  }
  const hubMove = (e: PointerEvent) => slide && !slide.touch && slide.id === e.pointerId && moveTo(e.clientX, e.clientY);
  function hubUp(e: PointerEvent) {
    if (!slide || slide.touch || slide.id !== e.pointerId) return;
    moveTo(e.clientX, e.clientY);
    // Said to the page it lies on: this was no swipe (DesignViewer.svelte `up`).
    if (slide.far) e.preventDefault();
    end();
  }
  // An engine that reports a finger as touch events only (swipePage.ts): the same slide from those.
  function hubTouch(e: TouchEvent) {
    if (e.type === 'touchstart') {
      const t = e.changedTouches[0];
      if (t && slides && !slide && e.touches.length === 1 && !fresh()) begin(t.identifier, true, t.clientX, t.clientY);
      return;
    }
    const t = slide?.touch ? Array.from(e.changedTouches).find((x) => x.identifier === slide!.id) : undefined;
    if (t) {
      moveTo(t.clientX, t.clientY);
      if (e.type === 'touchend') end();
    }
  }
  function hubClick(e: MouseEvent) {
    if (e.detail !== 0 && performance.now() - slid < 400) return;
    back();
  }

  function slotStyle(s: WheelSector): string {
    const p = (d: string) => `path('${d}')`;
    const v = [`left:${s.box.x}px`, `top:${s.box.y}px`, `width:${s.box.w}px`, `height:${s.box.h}px`, `--ox:${s.ox}px`, `--oy:${s.oy}px`, `--ri:${s.ri}px`, `--ro:${s.ro}px`, `--tx:${s.room.x}px`, `--ty:${s.room.y}px`, `--tw:${s.room.w}px`, `--th:${s.room.h}px`];
    for (const c of WHEEL_CORNERS) v.push(`--wk-${c}:${p(s.shape[c])}`, `--wf-${c}:${p(s.fill[c])}`);
    return v.join(';');
  }
  /** A group's mark: a second rim inside its own and an arrow out of it, at the slice's middle. */
  function opensMark(s: WheelSector): { line: string; notch: string } {
    const a = Math.atan2(s.cx - s.box.x - s.ox, s.oy - (s.cy - s.box.y));
    const at = (r: number, t: number) => `${(s.ox + r * Math.sin(t)).toFixed(2)} ${(s.oy - r * Math.cos(t)).toFixed(2)}`;
    const high = Math.max(4, Math.min(11, s.touch * 0.06));
    const r = s.ro - 4 - high;
    const half = (s.touch * 0.42) / s.ro;
    const n = (high * 1.15) / s.ro;
    return { line: `M ${at(r, a - half)} A ${r.toFixed(2)} ${r.toFixed(2)} 0 0 1 ${at(r, a + half)}`, notch: `M ${at(r, a - n)} L ${at(s.ro - 3.5, a)} L ${at(r, a + n)} Z` };
  }
  const plainFace = $derived((lay?.wide ?? wide) < wide);
</script>

{#snippet hubWords()}
  <span class="cp-wheel-hub" style:width="{type.side}px" style:height="{type.side}px" aria-hidden="true">
    {#if type.icon}<span class="cp-wm-hub-icon" style:font-size="{type.icon}px"><PanelIcon name="arrow-left" /></span>{/if}
    {#if type.name}<span class="cp-wheel-hub-name" style:font-size="{type.name}px" style:white-space="normal">{title}</span>{/if}
    {#key hub.key}
      <span class="cp-wheel-hub-now" data-lit={hub.lit || undefined}>
        {#if type.main && hub.main}<span class="cp-wheel-hub-main" style:font-size="{type.main}px" style:white-space="normal">{hub.main}</span>{/if}
        {#if type.word && hub.word}<span class="cp-wheel-hub-word" style:font-size="{type.word}px" style:white-space="normal">{hub.word}</span>{/if}
        {#if type.press && hub.press}<span class="cp-wheel-hub-press" style:font-size="{type.press}px">{hub.press}</span>{/if}
      </span>
    {/key}
  </span>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions: the keys inside are the controls; the group follows them for the hub, the arrows and Back. -->
<div
  class="cp-wheel cp-wm"
  data-form={form?.form}
  data-ring={ring.path.join('.')}
  data-plain={plainFace || undefined}
  style={plainFace ? `--look-face: ${FACE_STACK.inter}; --look-value-face: ${FACE_STACK.inter}; --cp-face: 1; font-family: ${FACE_STACK.inter}` : undefined}
  role="group"
  aria-label={[el.label ?? 'Wheel menu', ...(ring.group ? [ring.group.label] : [])].join(', ')}
  bind:this={box}
  bind:clientWidth={w}
  bind:clientHeight={h}
  onkeydowncapture={keyDown}
  onpointerdowncapture={downAny}
  ontouchstartcapture={touchAny}
  onpointerupcapture={() => (held = false)}
  onpointercancelcapture={() => (held = false)}
  onpointerover={(e) => (pointed = keyOf(e))}
  onpointerleave={() => {
    pointed = null;
    held = false;
  }}
  onfocusin={(e) => (focused = e.target instanceof Element && e.target.matches(':focus-visible') ? keyOf(e) : null)}
  onfocusout={() => (focused = null)}
  onclickcapture={clickAny}
>
  {#key `${ring.path.join('.')}|${lay?.page ?? 0}`}
    <div class="cp-wm-ring">
      {#if round}
        <svg class="cp-wheel-back" width={w} height={h} aria-hidden="true">
          <circle class="cp-wheel-well" cx={round.cx} cy={round.cy} r={round.r} />
          <circle class="cp-wheel-hubdisc" cx={round.cx} cy={round.cy} r={round.hub} />
        </svg>
      {:else if form?.form === 'unrolled' && form.head}
        <div class="cp-wheel-head" style:height="{form.head}px" aria-hidden="true">
          <span class="cp-wheel-hub-name">{title}</span>
          <span class="cp-wheel-hub-now" data-lit={hub.lit || undefined}>{hub.key === 'back' ? '' : [hub.main, hub.word, hub.press].filter(Boolean).join(' ')}</span>
        </div>
      {/if}
      {#if round && inside}
        {#if opens}
          <button type="button" class="cp-wm-hub" data-drag={slides || undefined} style:left="{round.cx}px" style:top="{round.cy}px" style:width="{round.hub * 2}px" style:height="{round.hub * 2}px" aria-label="Back from {title}" onpointerdown={hubDown} onpointermove={hubMove} onpointerup={hubUp} onpointercancel={cancelSlide} onlostpointercapture={hubLost} ontouchstart={hubTouch} ontouchmove={hubTouch} ontouchend={hubTouch} ontouchcancel={cancelSlide} onkeydown={once} onclick={hubClick}>{@render hubWords()}</button>
        {/if}
      {:else if round}
        <!-- svelte-ignore a11y_no_static_element_interactions: a slide from here is the second way to press a slice; every slice is a button of its own. -->
        <span class="cp-wm-hub" data-drag={slides || undefined} style:left="{round.cx}px" style:top="{round.cy}px" style:width="{round.hub * 2}px" style:height="{round.hub * 2}px" onpointerdown={hubDown} onpointermove={hubMove} onpointerup={hubUp} onpointercancel={cancelSlide} onlostpointercapture={hubLost} ontouchstart={hubTouch} ontouchmove={hubTouch} ontouchend={hubTouch} ontouchcancel={cancelSlide}>{@render hubWords()}</span>
      {/if}
      {#if form}
        {#each keys as k, i (i)}
          {@const s = form.sectors[i]}
          {#if s}
            <span class="cp-wheel-slot" data-wheel-key data-i={i} data-t={k.action ? 'action' : k.group ? 'group' : k.cell.t === 'slice' ? 'page' : k.cell.t} data-over={(slide?.far && slide.over === i) || undefined} style={slotStyle(s)}>
              {#if k.action && live}
                <ControlKey action={k.action} face={k.face} why={false} reason={shut ?? k.reason} name={k.spoken || null} like={longest} hint={k.press} {px} wide={lay!.wide} />
              {:else if k.action}
                <KeyStill face={k.face} why={false} reason={shut ?? k.reason} like={longest} hint={k.press} {px} wide={lay!.wide} words="{k.spoken} {humanName(k.action)}, {preview ? 'preview' : 'view only'}" />
              {:else}
                <span class="cp-key" data-page data-look={k.face.look} data-dim={k.reason !== null || undefined}>
                  {#if opens && !(preview && !k.group && k.cell.t === 'slice')}
                    <button type="button" class="cp-ab ab-btn" title={k.reason ?? undefined} aria-label={k.spoken || undefined} aria-disabled={k.reason !== null ? 'true' : undefined} aria-current={k.here ? 'page' : undefined} aria-expanded={k.group ? false : undefined} onkeydown={once} onclick={() => act(k)}><KeyFace face={k.face} note={k.face.note ?? ''} like={longest} {px} wide={lay!.wide} /></button>
                  {:else}
                    <span class="cp-ab"><span class="ab-btn"><KeyFace face={k.face} note={k.face.note ?? ''} like={longest} {px} wide={lay!.wide} /></span></span>
                  {/if}
                  {#if k.reason}<span class="cp-sr">{k.reason}</span>{/if}
                </span>
              {/if}
              <svg class="cp-wheel-mark" width={s.box.w} height={s.box.h} aria-hidden="true">
                {#each WHEEL_CORNERS as c (c)}<path data-corner={c} d={s.shape[c]} />{/each}
              </svg>
              {#if k.group}
                {@const m = opensMark(s)}
                <svg class="cp-wm-opens" width={s.box.w} height={s.box.h} aria-hidden="true"><path class="line" d={m.line} /><path class="notch" d={m.notch} /></svg>
              {/if}
            </span>
          {/if}
        {/each}
      {/if}
      {#if slide?.far && round && reach > round.hub}
        <svg class="cp-wheel-back" width={w} height={h} aria-hidden="true"><line class="cp-wm-thread" x1={round.cx + (round.hub * (slide.to[0] - round.cx)) / reach} y1={round.cy + (round.hub * (slide.to[1] - round.cy)) / reach} x2={slide.to[0]} y2={slide.to[1]} /></svg>
      {/if}
    </div>
  {/key}
  <span class="cp-sr" role="status">{inside && opens ? `${title}: ${ring.items.length} slices. Escape goes back.` : moved && opens ? `First ring: ${ring.items.length} slices.` : ''}</span>
</div>
