<script lang="ts" module>
  import type { CommentDraft } from './CommentBox.svelte';

  /** A comment that was typed and not sent when the player left the live view, by draft. */
  const unsent = new Map<string, CommentDraft>();
</script>

<script lang="ts">
  /**
   * The live view of one draft of the player's assistant (docs/plans/specs/mcp-cockpit-designs.md,
   * "The workspace"): the drawing follows the assistant's rounds by itself, marks what changed, and
   * takes the player's comments; the rounds before can be looked at, compared and gone back to.
   * - What is on the screen changes only as lib/designer/followRule.ts allows, so nothing swaps
   *   under a pointer or a dialog, and Save saves what the player saw (Rust checks the round too).
   * - It says of the assistant only what is known: the last round, whether it waits, what it read.
   * - One drawing element for every width: the layout moves around it.
   * It takes the place of the Cockpits page's content (AssistantDrafts.svelte).
   */
  import { onDestroy, tick, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import Copy from '@lucide/svelte/icons/copy';
  import MessageSquarePlus from '@lucide/svelte/icons/message-square-plus';
  import SquareDashed from '@lucide/svelte/icons/square-dashed';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { Button } from '@/components/ui/button';
  import CommentBox from './CommentBox.svelte';
  import CommentLayer from './CommentLayer.svelte';
  import DraftActions from './DraftActions.svelte';
  import DraftComments, { type CommentRow } from './DraftComments.svelte';
  import DraftDrawing from './DraftDrawing.svelte';
  import DraftFacts from './DraftFacts.svelte';
  import DraftShowOn from './DraftShowOn.svelte';
  import DraftVersions from './DraftVersions.svelte';
  import DzTabs from './DzTabs.svelte';
  import PartsList from './PartsList.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { designDraftsApi, type DesignComment, type DesignCommentOn, type DesignDraft, type DesignDraftComments } from '@/lib/contract/designDrafts';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { KIND_WORD, goneWords, locate, perhapsWords, placeName, sceneOf, type Scene, type ScenePanel } from '@/lib/designer/anchors';
  import { SHAPE_LABEL, panelsIn } from '@/lib/designer/designs';
  import { openTabs } from '@/lib/designer/openTabs.svelte';
  import { readDraft } from '@/lib/designer/drafts';
  import { onArea, onPage, readSpots, spotOf, spotOfMark, widened, type Rect, type Spot } from '@/lib/designer/draftSpots';
  import { createDraftView } from '@/lib/designer/draftView.svelte';
  import { FollowRule } from '@/lib/designer/followRule';
  import { roundChange, type RoundChange } from '@/lib/designer/rounds';
  import { flow } from '@/lib/designer/flow.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { panelFor } from '@/lib/designer/viewer';
  import { drafts } from '@/lib/stores/designDrafts.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { id, sample, game, full, onedit, onback, ondone }: { /** The draft. */ id: string; sample: TelemetrySignals; game: ReadonlySet<string> | null; full: boolean; onedit: (id: string, kind: DesignDraft['kind']) => void; onback: () => void; /** It was saved, replaced or discarded here. */ ondone: () => void } = $props();

  const uid = $props.id();
  /** As the store has it; undefined: it is gone. */
  const current = $derived(drafts.view.drafts.find((d) => d.id === id));
  const first = untrack(() => current!);
  /** The last there was, for the words once it is gone. */
  let draft = $state.raw<DesignDraft>(first);
  $effect(() => {
    if (current) draft = current;
  });
  const gone = $derived(!current);

  // ---- Which round is drawn ----------------------------------------------------------------------
  const rule = new FollowRule<DesignDraft>(first);
  let shown = $state.raw<DesignDraft>(first);
  let newest = $state.raw<DesignDraft>(first);
  /** The current round when it cannot be read. */
  let bad = $state.raw<{ round: number; error: string } | null>(null);
  function setBad(b: typeof bad) {
    bad = b;
    rule.unreadable(b?.round ?? null);
  }
  let following = $state(true);
  let held = $state(false);
  let pick = $state.raw<DesignDraft | null>(null);
  let compare = $state(false);
  let keep = $state(false);
  let page = $state(0);
  /** Said once, politely. */
  let said = $state('');
  let note = $state('');
  /** Rounds read here, by number: what changed needs the one before. */
  const kept = new Map<number, DesignDraft>([[first.round, first]]);
  let change = $state.raw<(RoundChange & { from: number; to: number }) | null>(null);
  let marking = $state(false);
  let markTimer: ReturnType<typeof setTimeout> | undefined;
  let stepTimer: ReturnType<typeof setTimeout> | undefined;
  const MARK_MS = 4000;

  const drawn = $derived(pick ?? shown);
  const view = createDraftView({ shown: () => drawn, keep: () => keep, game: () => game, full: () => full });
  const next = $derived(view.next);
  const scene = $derived(view.scene);
  const waits = $derived(newest !== shown);

  const readable = (d: DesignDraft) => readDraft(d, designer.data, { panels: designer.panels });
  const sceneIn = (kind: DesignDraft['kind'], r: Extract<ReturnType<typeof readable>, { ok: true }>) => sceneOf(kind, r.preview, (ref) => panelFor(ref, designer.panels));
  function changeOf(a: DesignDraft, b: DesignDraft) {
    const [x, y] = [readable(a), readable(b)];
    if (!x.ok || !y.ok) return null;
    return { ...roundChange(b.kind, x, y, { prev: sceneIn(b.kind, x), next: sceneIn(b.kind, y) }, designer.panels), from: a.round, to: b.round };
  }

  /** What the rule says now, on the screen; and when to look again. */
  function sync() {
    clearTimeout(stepTimer);
    rule.step();
    newest = rule.newest;
    held = rule.held;
    if (shown !== rule.shown) swapped(shown, rule.shown);
    const ms = rule.due();
    if (ms !== null) stepTimer = setTimeout(sync, Math.max(1, ms));
  }
  function swapped(was: DesignDraft, now: DesignDraft) {
    const name = view.pages[page]?.name;
    shown = now;
    keep = false;
    note = '';
    // The comment that was pointed at belongs to the drawing before.
    showing = null;
    change = changeOf(was, now);
    // The page stays by its name.
    const i = view.pages.findIndex((p) => p.name === name);
    page = i >= 0 ? i : Math.min(page, Math.max(0, view.pages.length - 1));
    marking = !!change?.marks.length;
    clearTimeout(markTimer);
    markTimer = setTimeout(() => (marking = false), MARK_MS);
    const n = change?.lines.length ?? 0;
    said = `Version ${now.round} is shown. ${n === 1 ? '1 change' : `${n} changes`}.`;
    void tick().then(() => requestAnimationFrame(() => rule.painted()));
  }
  function hold(name: string, on: boolean) {
    rule.hold(name, on);
    sync();
  }

  // A round arrives. Only its number says so: every read of the drafts makes new objects.
  const incoming = $derived(current?.round ?? 0);
  $effect(() => {
    void incoming;
    untrack(() => {
      const d = current;
      if (!d || d.round === rule.newest.round) return;
      const r = readable(d);
      if (!r.ok) {
        setBad({ round: d.round, error: r.error });
        said = `Version ${d.round} cannot be read. The last good one stays.`;
        return;
      }
      setBad(null);
      kept.set(d.round, d);
      rule.arrive(d);
      sync();
      if (rule.shown !== d) said = `Version ${d.round} is here.`;
    });
  });

  // Opened on a later round: what it changed is asked for once.
  let asked = '';
  $effect(() => {
    const d = drawn;
    const before = d.round - 1;
    untrack(() => {
      const k = `${d.round}`;
      if (before < 1 || asked === k || (change && change.to === d.round)) return;
      asked = k;
      const show = (p: DesignDraft | null) => {
        if (!p || drawn !== d) return;
        kept.set(p.round, p);
        change = changeOf(p, d);
      };
      const have = kept.get(before);
      if (have) show(have);
      else void designDraftsApi.round(id, before).then(show).catch(() => {});
    });
  });

  // ---- What holds it -----------------------------------------------------------------------------
  let busy = $state(false);
  let asking = $state(false);
  let menu = $state(false);
  let drawing = $state(false);
  let box = $state<CommentDraft | null>(untrack(() => unsent.get(id) ?? null));
  unsent.delete(untrack(() => id));
  $effect(() => {
    const now = { busy, dialog: asking || menu, box: !!box || drawing, look: !!pick || compare };
    untrack(() => {
      for (const [k, on] of Object.entries(now)) rule.hold(k, on);
      sync();
    });
  });
  $effect(() => {
    const on = following;
    untrack(() => {
      rule.following = on;
      sync();
    });
  });

  let root = $state<HTMLElement | null>(null);
  let bar = $state<HTMLElement | null>(null);
  $effect(() => {
    const inside = (e: Event) => !!root && e.target instanceof Node && root.contains(e.target);
    const down = (e: PointerEvent) => {
      if (!inside(e)) return;
      rule.press();
      hold('pointer', true);
    };
    const up = () => {
      rule.release();
      hold('pointer', false);
    };
    const key = (e: KeyboardEvent) => void (!e.repeat && inside(e) && rule.press());
    const keyUp = () => rule.release();
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('pointerup', up, true);
    window.addEventListener('pointercancel', up, true);
    window.addEventListener('blur', up);
    window.addEventListener('keydown', key, true);
    window.addEventListener('keyup', keyUp, true);
    return () => {
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('pointerup', up, true);
      window.removeEventListener('pointercancel', up, true);
      window.removeEventListener('blur', up);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('keyup', keyUp, true);
    };
  });
  const barOut = (e: FocusEvent) => {
    if (!bar?.contains(e.relatedTarget as Node | null)) hold('focus', false);
  };
  // The bar goes with the draft, and no event says that the pointer left it.
  $effect(() => {
    if (!bar) untrack(() => (rule.hold('over', false), rule.hold('focus', false)));
  });

  /** A click on Save and its like counts: it was made on what is shown, a moment after it came. */
  function may(no = rule.mayAct()): boolean {
    if (no === 'settling' || no === 'changed') note = 'The drawing just changed. Look at it, then press again.';
    return !no;
  }
  function showNow() {
    pick = null;
    compare = false;
    rule.showNow();
    sync();
    void tick().then(() => drawArea?.focus({ preventScroll: true }));
  }

  // ---- Rounds before -----------------------------------------------------------------------------
  let other = $state.raw<DesignDraft | null>(null);
  let withNow = $state(false);
  async function roundOf(n: number): Promise<DesignDraft | null> {
    const have = kept.get(n);
    if (have) return have;
    try {
      const d = await designDraftsApi.round(id, n);
      if (d) {
        kept.set(n, d);
        return d;
      }
      toast('info', `Version ${n} is not kept any more`);
    } catch (e) {
      toast('error', 'That version could not be read', toContractError(e).message);
    }
    return null;
  }
  async function look(n: number | null) {
    if (box || drawing) toDrawing();
    const d = n === null ? null : await roundOf(n);
    if (n !== null && !d) return;
    pick = d && d.round !== shown.round ? d : null;
    note = '';
    // Back at the newest, the player asked for it.
    if (n === null) rule.showNow();
    page = Math.min(page, Math.max(0, view.pages.length - 1));
    marking = false;
    sync();
    if (!wide) tab = 'drawing';
  }
  async function goBack() {
    const to = pick;
    if (!to || goOff || !may(rule.mayGoBack())) return;
    busy = true;
    try {
      // The round the player had on the screen, or was told cannot be read; never one that only came.
      const d = await designDraftsApi.goBack(id, bad?.round ?? shown.round, to.round);
      if (!d) toast('info', 'Not changed', 'Your assistant handed in a newer version in the meantime. Look at it first.');
      await drafts.load();
      if (d) {
        // The same content under a new number: at once, as the player asked for it.
        kept.set(d.round, d);
        setBad(null);
        rule.arrive(drafts.view.drafts.find((x) => x.id === id && x.round === d.round) ?? d);
        pick = null;
        compare = false;
        rule.showNow();
        said = `Version ${to.round} is back, as version ${d.round}.`;
      }
    } catch (e) {
      toast('error', 'Not changed', toContractError(e).message);
    } finally {
      busy = false;
      sync();
    }
    await tick();
    bar?.querySelector<HTMLElement>('button')?.focus();
  }
  /** Another round waits to be looked at first. */
  const goOff = $derived(busy || waits || !view.reading.ok);
  const versions = $derived((Array.isArray(draft.rounds) ? draft.rounds : []).map((r) => r.round));
  const others = $derived([...new Set([...versions, shown.round])].filter((n) => n !== drawn.round && n !== bad?.round).sort((a, b) => b - a));
  const canCompare = $derived(others.length > 0 || (!!view.over && !gone));
  async function toggleCompare() {
    if (compare) {
      compare = false;
      return;
    }
    await compareWith(others.length ? String(others[0]) : 'now');
    compare = withNow || !!other;
  }
  async function compareWith(v: string) {
    withNow = v === 'now';
    other = withNow ? null : await roundOf(Number(v));
  }
  const otherView = createDraftView({ shown: () => other ?? drawn });
  const otherPage = $derived.by(() => {
    if (withNow) return view.nowPage(page);
    const i = otherView.pages.findIndex((p) => p.name === view.pages[page]?.name);
    return i >= 0 ? i : otherView.pages.length ? Math.min(page, otherView.pages.length - 1) : 0;
  });
  const otherName = $derived(withNow ? 'Yours now' : `Version ${other?.round ?? ''}`);
  /** Side by side or, where that is too narrow, one at a time. */
  let flip = $state(false);

  // ---- Sample or live values: not kept -----------------------------------------------------------
  let live = $state(false);
  const streaming = $derived(!!telemetry.status?.streaming);
  const values = $derived(live && streaming ? undefined : sample);

  // ---- Layout ------------------------------------------------------------------------------------
  let width = $state(0);
  let winH = $state(800);
  const wide = $derived(width >= 720);
  const ultra = $derived(width >= 1600);
  let tab = $state<'drawing' | 'comments' | 'versions'>('drawing');
  const side = $derived(tab === 'versions' ? 'versions' : 'comments');
  const max = $derived(Math.max(220, Math.min(ultra ? 1100 : 900, winH * (wide ? 0.62 : 0.5))));
  const beside = $derived(compare && ultra);
  /** The other one is on the screen, in the place of the one that takes comments. */
  const flipped = $derived(compare && !beside && flip);
  // The steps above the page give the drawing their place.
  $effect(() => {
    flow.live = true;
    return () => void (flow.live = false);
  });
  let barH = $state(0);

  // ---- Where things are in the drawing -----------------------------------------------------------
  let frame = $state<HTMLElement | null>(null);
  let drawArea = $state<HTMLElement | null>(null);
  let spots = $state.raw<readonly Spot[]>([]);
  /** The places with tabs of a page as drawn, and what is open in them: a comment opens the tab of its panel. */
  const tabsOf = `${uid}-draft`;
  const opened = $derived.by(() => {
    const pg = next?.design?.pages[page];
    return pg ? pg.panels.map((x) => (x.tabs ? openTabs.get(`${tabsOf}|${pg.id}`, x.id) : '')).join() : '';
  });
  function openFor(panel: ScenePanel | undefined, at = page) {
    const pg = next?.design?.pages[at];
    const place = panel?.tab && pg?.panels.find((x) => x.id === panel.tab!.place);
    const ref = place && panelsIn(place)[panel!.tab!.at];
    if (ref) openTabs.set(`${tabsOf}|${pg!.id}`, place.id, ref);
  }
  function measure(): readonly Spot[] {
    spots = frame && scene && frame.offsetWidth ? readSpots(frame, scene, page) : [];
    return spots;
  }
  $effect(() => {
    const f = frame;
    void scene;
    void page;
    void values;
    void view.panels;
    void opened;
    if (!f) return;
    let stop = false;
    let raf = 0;
    const soon = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => !stop && measure());
    };
    void tick().then(soon);
    const o = new ResizeObserver(soon);
    o.observe(f);
    return () => {
      stop = true;
      cancelAnimationFrame(raf);
      o.disconnect();
    };
  });

  // ---- Comments ----------------------------------------------------------------------------------
  $effect(() => void drafts.readComments(id));
  const NONE: DesignDraftComments = { state: 'ok', comments: [], waiting: false };
  const talk = $derived(drafts.comments[id] ?? NONE);
  const waiting = $derived(!gone && (drafts.comments[id]?.waiting ?? draft.waiting));
  /** Between two waits lies a moment: the words do not change for it. */
  let waitingShown = $state(false);
  const LINGER_MS = 5000;
  $effect(() => {
    if (waiting) return void (waitingShown = true);
    const t = setTimeout(() => (waitingShown = false), LINGER_MS);
    return () => clearTimeout(t);
  });
  let sending = $state(false);
  let error = $state<string | null>(null);
  let showing = $state<string | null>(null);
  /** Under the keyboard's focus in the list of parts. */
  let looked = $state.raw<Spot | null>(null);
  /** What the rounds held that the comments were made on, by number: how many alike there were. Null: not kept. */
  let before = $state.raw<Readonly<Record<number, Scene | null>>>({});
  const madeOn = $derived([...new Set(talk.comments.map((c) => c.round))].join());
  const reading = new Set<number>();
  $effect(() => {
    void madeOn;
    untrack(() => {
      for (const { round } of talk.comments) if (!(round in before) && !reading.has(round)) void readBefore(round);
    });
  });
  async function readBefore(n: number) {
    reading.add(n);
    try {
      const d = kept.get(n) ?? (versions.includes(n) ? await designDraftsApi.round(id, n) : null);
      const r = d && readable(d);
      before = { ...before, [n]: d && r?.ok ? sceneIn(d.kind, r) : null };
    } catch {
      // Not known this time: only what did not move is marked.
    } finally {
      reading.delete(n);
    }
  }
  /** Where a place picked in `round` is in what is drawn. */
  const whereIs = (on: DesignCommentOn, round: number) => (scene ? locate(on, scene, round === drawn.round ? scene : (before[round] ?? null)) : null);
  const placed = $derived(talk.comments.map((c, i) => ({ c, n: i + 1, at: whereIs(c.on, c.round) })));
  const rows = $derived<CommentRow[]>(placed.map(({ c, n, at }) => ({ c, n, about: placeName(c.on, draft.kind), gone: at ? null : goneWords(c.on, drawn.round), movedTo: at?.movedTo ?? null, perhaps: at?.perhaps && c.round in before ? perhapsWords(c.round) : null })));
  const marks = $derived(
    placed.flatMap(({ c, n, at }) => {
      const r = at && !at.perhaps && at.page === page ? spotOf(spots, at) : null;
      return r ? [{ id: c.id, n, text: c.text, state: c.state, at: r }] : [];
    }),
  );
  const changed = $derived(marking && !pick && change?.to === drawn.round ? change.marks.flatMap((m) => (m.page === page ? [spotOfMark(spots, m)] : [])).filter((r) => r !== null) : []);
  const rectOf = (on: DesignCommentOn, round: number): Rect | null => {
    // The whole of it needs no mark.
    if (on.what === 'all') return null;
    const at = whereIs(on, round);
    if (!at || (at.page !== null && at.page !== page)) return null;
    return spotOf(spots, at) ?? { x: 0, y: 0, w: 1, h: 1 };
  };
  const picked = $derived.by(() => {
    if (looked) return looked;
    if (box) return rectOf(box.on, box.round);
    const c = talk.comments.find((x) => x.id === showing);
    return c ? rectOf(c.on, c.round) : null;
  });
  const counts = $derived.by(() => {
    const n = { open: 0, seen: 0, answered: 0 };
    for (const c of talk.comments) n[c.state]++;
    return n;
  });
  const total = $derived(talk.comments.length);
  const countWords = $derived(total ? `${total === 1 ? '1 comment' : `${total} comments`}: ${[counts.open && `${counts.open} not read yet`, counts.seen && `${counts.seen} read`, counts.answered && `${counts.answered} answered`].filter(Boolean).join(', ')}` : 'No comments yet');

  // An answer that came is said once.
  let answers = -1;
  const answersKey = $derived(talk.comments.filter((c) => c.state === 'answered').map((c) => `${c.id}${c.answer?.at}`).join());
  $effect(() => {
    void answersKey;
    const known = !!drafts.comments[id];
    untrack(() => {
      const n = counts.answered;
      if (answers >= 0 && n > answers) said = n - answers === 1 ? 'Your assistant answered a comment.' : `Your assistant answered ${n - answers} comments.`;
      if (known) answers = n;
    });
  });

  /** Not read for a while: perhaps the assistant's program is an older one. */
  const UNREAD_S = 120;
  const unread = $derived(!waitingShown && talk.comments.some((c) => c.state === 'open' && now / 1000 - c.changed > UNREAD_S));

  let opener: HTMLElement | null = null;
  let nudge = $state.raw<{ text: string } | null>(null);
  /** The tab the box is in: it is never open where nobody sees it. */
  const toBox = () => void (tab = wide ? 'comments' : 'drawing');
  const laidOut = $derived(width > 0);
  $effect(() => {
    // Also one that was not sent last time, and when the window gets wider or narrower.
    if (box === null || !laidOut) return;
    void wide;
    untrack(toBox);
  });
  /** Words in the box that would be lost. */
  const typed = () => !!box && (box.comment ? box.text !== talk.comments.find((c) => c.id === box!.comment)?.text : !!box.text.trim());
  function keepBox(text: string) {
    nudge = { text };
    toBox();
  }
  function write(on: DesignCommentOn) {
    // The place names the round it was picked in; a click a moment after a swap is not for this one.
    if (rule.mayPick()) {
      note = 'The drawing just changed. Look at it, then click again.';
      drawing = false;
      return;
    }
    drawing = false;
    // A click beside it does not end an edit.
    if (box?.comment) return keepBox('Save or cancel this comment first.');
    if (!box) opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    error = null;
    showing = null;
    // Another place for a text that is there: the text stays.
    const was = box?.text ?? '';
    box = { comment: null, round: drawn.round, on, wider: scene ? widened(on, scene) : [on], text: was };
    toBox();
  }
  /** What is commented on is in sight: a tab that was picked opens. */
  function pickSpot(s: Spot | null, on: DesignCommentOn) {
    if (s?.behind && !rule.mayPick()) openFor(s.panel);
    write(on);
  }
  function toDrawing() {
    drawing = false;
    if (box && !box.text.trim()) box = null;
  }
  async function send() {
    const b = box;
    if (!b || sending) return;
    sending = true;
    error = null;
    try {
      const c = await designDraftsApi.putComment({ id, comment: b.comment, round: b.round, on: $state.snapshot(b.on) as DesignCommentOn, text: b.text.trim() });
      if (!c) error = 'this draft is not there any more.';
      else {
        box = null;
        nudge = null;
        showing = c.id;
        said = b.comment ? 'Comment saved.' : 'Comment sent.';
        await drafts.readComments(id);
        if (wide) tab = 'comments';
        await back();
      }
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      sending = false;
    }
  }
  async function back() {
    await tick();
    const to = opener?.isConnected && opener !== document.body ? opener : drawArea;
    opener = null;
    to?.focus({ preventScroll: true });
  }
  function cancel() {
    box = null;
    nudge = null;
    error = null;
    void back();
  }
  function edit(c: DesignComment) {
    if (box?.comment === c.id) return keepBox('');
    if (typed()) return keepBox(box?.comment ? 'Save or cancel this comment first.' : 'Send or cancel this comment first.');
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    error = null;
    box = { comment: c.id, round: c.round, on: c.on, wider: [c.on], text: c.text };
    const at = whereIs(c.on, c.round);
    if (at?.page != null) page = at.page;
    openFor(at?.panel);
    toBox();
  }
  function showComment(c: DesignComment) {
    showing = c.id;
    flip = false;
    const at = whereIs(c.on, c.round);
    if (at?.page != null) page = at.page;
    openFor(at?.panel);
    if (!wide) tab = 'drawing';
  }
  async function markClicked(cid: string) {
    showing = cid;
    tab = 'comments';
    await tick();
    const li = root?.querySelector<HTMLElement>(`[data-comment="${CSS.escape(cid)}"]`);
    li?.scrollIntoView({ block: 'nearest' });
    li?.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
  }
  async function act(f: () => Promise<unknown>, title: string) {
    busy = true;
    try {
      await f();
      await drafts.readComments(id);
    } catch (e) {
      toast('error', title, toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function remove(ids: string[]) {
    if (box?.comment && ids.includes(box.comment)) box = null;
    await act(() => designDraftsApi.deleteComments(id, ids), 'Not deleted');
    await tick();
    if (document.activeElement === document.body) sideEl?.focus({ preventScroll: true });
  }
  let sideEl = $state<HTMLElement | null>(null);

  const ASK = 'check my comments';
  async function copyAsk() {
    try {
      await navigator.clipboard.writeText(ASK);
      toast('success', 'Copied', 'Paste it in the chat of your assistant.');
    } catch {
      toast('error', 'Could not copy', `Type it yourself: ${ASK}`);
    }
  }

  // ---- Time --------------------------------------------------------------------------------------
  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(t);
  });
  function ago(at: number): string {
    const s = Math.max(0, now / 1000 - at);
    const n = (v: number, w: string) => `${v} ${w}${v === 1 ? '' : 's'} ago`;
    return s < 60 ? 'less than a minute ago' : s < 3600 ? n(Math.floor(s / 60), 'minute') : s < 86_400 ? n(Math.floor(s / 3600), 'hour') : n(Math.floor(s / 86_400), 'day');
  }

  function escape(e: KeyboardEvent) {
    // The innermost thing first; never the live view itself.
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    if (drawing) drawing = false;
    else if (box) toDrawing();
    else if (compare) compare = false;
    else if (pick) void look(null);
    else return;
    e.preventDefault();
  }
  // Opened by a click on the card, which is gone: its place is this heading.
  let title = $state<HTMLElement | null>(null);
  $effect(() => title?.focus({ preventScroll: true }));
  $effect(() => root?.closest('main')?.scrollTo({ top: 0 }));
  onDestroy(() => {
    clearTimeout(markTimer);
    clearTimeout(stepTimer);
    if (box?.text.trim() && drafts.view.drafts.some((d) => d.id === id)) unsent.set(id, $state.snapshot(box) as CommentDraft);
  });
  const pieces = $derived({
    design: next?.design ?? null,
    overlay: next?.overlay ?? null,
    panel: draft.kind === 'panel' ? (next?.panels[0]?.panel ?? null) : null,
    look: draft.kind === 'look' ? (next?.looks[0]?.look ?? null) : null,
  });
  const otherPieces = $derived.by(() => {
    if (withNow) {
      const o = view.over;
      return { design: view.nowDesign, overlay: view.nowOverlay, panel: o && draft.kind === 'panel' ? (designer.data.panels[o.id]?.panel ?? null) : null, look: o && draft.kind === 'look' ? (designer.data.looks[o.id] ?? null) : null };
    }
    const n = otherView.next;
    return { design: n?.design ?? null, overlay: n?.overlay ?? null, panel: draft.kind === 'panel' ? (n?.panels[0]?.panel ?? null) : null, look: draft.kind === 'look' ? (n?.looks[0]?.look ?? null) : null };
  });
  const sideTabs = $derived([
    { id: 'comments' as const, label: total ? `Comments (${total})` : 'Comments' },
    { id: 'versions' as const, label: 'Versions' },
  ]);
</script>

<svelte:window bind:innerHeight={winH} />

{#snippet commentBox()}
  {#if box}<CommentBox bind:box bind:nudge kind={draft.kind} {sending} {error} onsend={() => void send()} oncancel={cancel} />{/if}
{/snippet}

{#snippet tools()}
  {#if !gone}
    {#if canCompare}<Button size="sm" variant={compare ? 'secondary' : 'outline'} class="pointer-coarse:min-h-11" aria-pressed={compare} onclick={() => void toggleCompare()}><Columns2 aria-hidden="true" /> Compare</Button>{/if}
    {#if draft.kind !== 'look'}<DraftShowOn {id} live={live && streaming} bind:menu />{/if}
  {/if}
{/snippet}

<!-- As high in every state: it changes at each wait and comment, and nothing under it may move for that. -->
{#snippet facts()}
  <div class="grid min-w-0 gap-1 text-[13px]">
    <p class={wide ? 'min-h-[1lh]' : 'min-h-[2lh]'} data-draft-status><span class="font-medium">Version {newest.round}</span>, {ago(newest.updated)}{#if newest.restored}<span class="text-muted-foreground">, version {newest.restored} again</span>{/if}. <span class="text-muted-foreground">{countWords}.</span></p>
    <div class="grid min-w-0 items-center" data-draft-waiting={waitingShown ? 'yes' : 'no'}>
      <p class={['[grid-area:1/1]', !waitingShown && 'invisible']}><span class="bg-success mr-1.5 inline-block size-2 rounded-full align-middle" aria-hidden="true"></span>Your assistant is waiting for your comments.</p>
      <p class={['[grid-area:1/1]', waitingShown && 'invisible']}><span class="text-muted-foreground">Your assistant reads comments only while it runs and asks. Say "{ASK}" in its chat.</span> <Button size="xs" variant="outline" class="pointer-coarse:min-h-11" aria-label='Copy "{ASK}"' onclick={() => void copyAsk()}><Copy aria-hidden="true" /> Copy</Button></p>
    </div>
  </div>
{/snippet}

<!-- Always there, so nothing below moves when a round comes; outside the action bar. -->
{#snippet news()}
  <div class="flex min-h-9 min-w-0 flex-wrap items-center gap-x-3 gap-y-1 text-[13px] pointer-coarse:min-h-12" data-draft-news>
    {#if bad && !gone}<span class="text-destructive flex min-w-0 items-start gap-1.5 [overflow-wrap:anywhere]"><CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> Version {bad.round} cannot be read: {bad.error} You still see version {drawn.round}.</span>
    {:else if waits && !gone}<span class="font-medium">Version {newest.round} is here.</span><Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={showNow}>Show it now</Button><span class="text-muted-foreground text-[12px]">{following && held ? (box ? 'It comes by itself when you send or cancel your comment.' : 'It comes by itself when you are done here.') : ''}</span>
    {:else if pick}<span>{note || `You are looking at version ${pick.round}.`}</span><Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => void look(null)}>Back to version {newest.round}</Button>
    {:else if note}<span>{note}</span>{/if}
  </div>
{/snippet}

{#snippet switches()}
  <div class="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
    <div class="dl-follow flex w-fit items-center pointer-coarse:min-h-11"><SwitchRow id="{uid}-f" label="Follow changes" size="sm" checked={following} onchange={(v) => (following = v)} /></div>
    {#if draft.kind !== 'look'}
      <div class="flex items-center gap-1" role="group" aria-label="Values shown">
        <Button size="xs" variant={live && streaming ? 'ghost' : 'secondary'} class="pointer-coarse:min-h-11" aria-pressed={!(live && streaming)} onclick={() => (live = false)}>Sample values</Button>
        <Button size="xs" variant={live && streaming ? 'secondary' : 'ghost'} class="pointer-coarse:min-h-11" aria-pressed={live && streaming} disabled={!streaming} aria-describedby={streaming ? undefined : `${uid}-live`} onclick={() => (live = true)}>Live values</Button>
      </div>
      {#if !streaming}<span id="{uid}-live" class="text-muted-foreground text-[12px]">Live values need running telemetry: an open display keeps it running.</span>{/if}
    {/if}
  </div>
{/snippet}

{#snippet pageTabs()}
  {#if view.pages.length > 1}
    <div class="flex flex-wrap items-center gap-1" role="group" aria-label="Page shown">
      {#each view.pages as p, i (p.id)}<Button size="xs" variant={i === page ? 'secondary' : 'ghost'} class="pointer-coarse:min-h-11" aria-pressed={i === page} onclick={() => (page = i)}>{p.name}</Button>{/each}
    </div>
  {/if}
{/snippet}

{#snippet compareRow()}
  {#if compare}
    <div class="flex min-w-0 flex-wrap items-center gap-2 text-[13px]">
      <label class="flex items-center gap-2">Compare version {drawn.round} with
        <select class="border-input bg-background h-8 rounded-md border px-2 text-[13px] pointer-coarse:h-11" value={withNow ? 'now' : String(other?.round ?? '')} onchange={(e) => void compareWith(e.currentTarget.value)}>
          {#each others as n (n)}<option value={String(n)}>Version {n}</option>{/each}
          {#if view.over}<option value="now">Yours now</option>{/if}
        </select>
      </label>
      {#if !beside}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-pressed={flip} onclick={() => { flip = !flip; drawing = false; }}>{flip ? `Show version ${drawn.round}` : `Show ${withNow ? 'yours now' : `version ${other?.round ?? ''}`}`}</Button>{/if}
    </div>
  {/if}
{/snippet}

<!-- One drawing element for every width. In a narrow window it comes first and all else under it. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section bind:this={root} bind:clientWidth={width} class="dl-room grid min-w-0 grid-cols-[minmax(0,1fr)] gap-3" style:--dl-bar="{barH}px" aria-labelledby="{uid}-t" data-draft-workspace={id} data-layout={ultra ? 'ultra' : wide ? 'wide' : 'narrow'} onkeydown={escape}>
  <div class="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2">
    <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={onback}><ArrowLeft aria-hidden="true" /> Cockpits</Button>
    <h2 bind:this={title} id="{uid}-t" tabindex="-1" class={['min-w-0 flex-1 text-[16px] font-semibold outline-none [overflow-wrap:anywhere]', wide && 'basis-60']}>{view.over ? `Change of ${view.over.name}` : view.name}</h2>
    {#if wide}{@render tools()}{/if}
  </div>

  {#if gone}
    <div class="dz-box flex flex-wrap items-center gap-3 p-3 text-[13px]" role="status">
      <span class="min-w-48 flex-1">This draft is not there any more: it was saved, discarded or removed, or drafts were turned off.{box?.text.trim() ? ' Your comment was not sent.' : ''}</span>
      <Button size="sm" class="pointer-coarse:min-h-11" onclick={onback}>Back to Cockpits</Button>
    </div>
  {:else if wide}{@render facts()}{/if}

  {#if wide}{@render news()}{/if}
  <p class="sr-only" role="status" aria-live="polite">{said}</p>

  {#if !wide}<DzTabs tabs={[{ id: 'drawing', label: 'Drawing' }, ...sideTabs]} value={tab} onselect={(t) => (tab = t)} label="Parts of the live view" idBase="{uid}-n" size="sm" />{/if}
  {#if !wide && tab !== 'drawing'}{@render news()}{/if}

  <div class={['grid min-w-0 items-start gap-4', ultra ? 'grid-cols-[260px_minmax(0,1fr)_380px]' : wide ? 'grid-cols-[minmax(0,1fr)_340px]' : 'grid-cols-[minmax(0,1fr)]']}>
    <div class={['grid min-w-0 gap-3', ultra && 'order-2']} hidden={!wide && tab !== 'drawing'} role={wide ? undefined : 'tabpanel'} aria-labelledby={wide ? undefined : `${uid}-n-tab-drawing`}>
      {#if wide}
        {@render switches()}
        {@render pageTabs()}
        {@render compareRow()}
      {/if}
      <div class={['grid min-w-0 gap-3', beside && 'grid-cols-2']}>
        {#if compare}
          <figure class="grid min-w-0 content-start gap-1" hidden={!beside && !flip} data-draft-other>
            <figcaption class="text-muted-foreground text-[12px]">{otherName}</figcaption>
            {#if otherPage < 0}<p class="text-muted-foreground rounded-md border border-dashed p-4 text-center text-[12.5px]">This page is new.</p>
            {:else}<DraftDrawing {...otherPieces} page={otherPage} panels={withNow ? designer.panels : otherView.panels} looks={withNow ? designer.looks : otherView.looks} sample={values} {max} large />{/if}
          </figure>
        {/if}
        <figure bind:this={drawArea} tabindex="-1" class="grid min-w-0 content-start gap-1 outline-none" hidden={flipped} data-draft-drawn={drawn.round}>
          <figcaption class="text-muted-foreground text-[12px]">Version {drawn.round}{next?.design ? ` · ${SHAPE_LABEL[next.design.hints.shape]}` : next?.overlay ? ` · ${next.overlay.w} x ${next.overlay.h}` : ''} · {live && streaming ? 'live values' : 'sample values'}</figcaption>
          {#if view.reading.ok}
            <DraftDrawing {...pieces} {page} panels={view.panels} looks={view.looks} sample={values} {max} large {tabsOf} bind:frame>
              {#snippet layer()}
                {#if !gone}
                  <CommentLayer {spots} {changed} {picked} tint={!!looked || !!box} comments={marks} {drawing} {measure} onpick={(s) => pickSpot(s, s ? s.on : scene?.pages[page]?.name ? onPage(scene, page) : { what: 'all' })} onarea={(r) => scene && write(scene.kind === 'look' ? { what: 'all' } : onArea(scene, page, r))} oncomment={(c) => void markClicked(c)} oncancel={() => ((drawing = false), void back())} />
                {/if}
              {/snippet}
            </DraftDrawing>
          {:else}<p class="text-destructive text-[13px]">Version {drawn.round} cannot be read: {view.reading.error}</p>{/if}
        </figure>
      </div>
      {#if !wide}
        {@render news()}
        {#if !gone}{@render commentBox()}{/if}
        {@render compareRow()}
        {@render pageTabs()}
      {/if}
      {#if !gone}
        {#if flipped}<p class="text-muted-foreground text-[12.5px]" data-draft-flipped>Show version {drawn.round} to comment.</p>
        {:else}
          <div class="flex flex-wrap items-center gap-2">
            <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => write({ what: 'all' })}><MessageSquarePlus aria-hidden="true" /> Comment on the whole {KIND_WORD[draft.kind]}</Button>
            {#if draft.kind !== 'look'}<Button size="sm" variant={drawing ? 'secondary' : 'outline'} class="pointer-coarse:min-h-11" aria-pressed={drawing} onclick={() => { if (!drawing) opener = document.activeElement as HTMLElement; drawing = !drawing; }}><SquareDashed aria-hidden="true" /> Draw an area</Button>{/if}
            {#if drawing}<span class="text-muted-foreground text-[12.5px]" role="status">Drag over the drawing, or use the arrow keys and Enter. Escape cancels.</span>{/if}
          </div>
          <PartsList {spots} title={draft.kind === 'panel' ? 'Parts of this panel' : 'Parts of this page'} onlook={(s) => (looked = s)} onpick={(s) => pickSpot(s, s.on)} />
        {/if}
      {/if}
      {#if !wide}
        {#if !gone}{@render facts()}{/if}
        {@render switches()}
        <div class="flex flex-wrap items-center gap-2 empty:hidden">{@render tools()}</div>
      {/if}
      {#if change && change.to === drawn.round}
        <div data-draft-changes>
          <h3 class="text-[13px] font-semibold">Changed since version {change.from}</h3>
          {#if change.lines.length}<ul class="list-disc pl-4 text-[12.5px] [overflow-wrap:anywhere]">{#each change.lines as l, i (i)}<li>{l}</li>{/each}</ul>
          {:else}<p class="text-muted-foreground text-[12.5px]">Nothing: it is the same.</p>{/if}
        </div>
      {/if}
      {#if !gone && !pick && view.reading.ok}
        <section class="grid min-w-0 gap-2.5" aria-labelledby="{uid}-s">
          <h3 id="{uid}-s" class="text-[13px] font-semibold">Before you save</h3>
          {#if view.fileNewer}<p class="text-warning text-[12.5px]">Your designs file was made by a newer version of the app: this draft can be saved once the app is updated.</p>
          {:else if shown.replaces && !view.over}<p class="text-muted-foreground text-[12.5px]">It was a change of one of yours that is no longer there: it can be saved as new.</p>{/if}
          <DraftFacts {view} bind:keep />
          {#if !wide}
            {#if view.cannotAdd}<p class="text-muted-foreground text-[12.5px]">No room for another {draft.kind === 'overlay' ? 'overlay' : 'design'}: delete one to save this as new.</p>{/if}
            {#if view.over && (draft.kind === 'design' || draft.kind === 'overlay')}<div><Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={() => onedit(view.over!.id, draft.kind)}>Open yours in the Designer</Button></div>{/if}
          {/if}
        </section>
      {/if}
    </div>

    <div class={['min-w-0', ultra ? 'contents' : 'grid gap-3']} hidden={!wide && tab === 'drawing'}>
      {#if wide && !ultra}<DzTabs tabs={sideTabs} value={side} onselect={(t) => (tab = t)} label="Comments and versions" idBase="{uid}-w" size="sm" />{/if}
      <div bind:this={sideEl} tabindex="-1" class={['grid min-w-0 content-start gap-2.5 outline-none', ultra && 'order-3']} hidden={!ultra && (wide ? side : tab) !== 'comments'} role={ultra ? 'region' : 'tabpanel'} aria-label="Comments">
        {#if ultra}<h3 class="text-[14px] font-semibold">Comments</h3>{/if}
        {#if wide && !gone}{@render commentBox()}{/if}
        <DraftComments {rows} file={talk.state} now={showing} busy={busy || gone} onshow={showComment} onedit={edit} onreopen={(c) => void act(() => designDraftsApi.reopenComment(id, c.id), 'Not opened again')} ondelete={(ids) => void remove(ids)} />
        {#if unread && !gone}<p class="text-muted-foreground text-[12px]" data-draft-restart>If your assistant cannot find your comments, restart its program so that it uses this version of StarOrg Codex.</p>{/if}
      </div>
      <div class={['min-w-0', ultra && 'order-1']} hidden={!ultra && (wide ? side : tab) !== 'versions'} role={ultra ? 'region' : 'tabpanel'} aria-label="Versions">
        {#if ultra}<h3 class="mb-2 text-[14px] font-semibold">Versions</h3>{/if}
        <DraftVersions {draft} shown={drawn.round} newest={newest.round} unreadable={bad?.round ?? null} {ago} onpick={(n) => void look(n)} />
      </div>
    </div>
  </div>

  {#if !gone}
    <div bind:this={bar} bind:clientHeight={barH} class={['bg-background sticky -bottom-4 z-30 -mb-4 flex min-w-0 items-center gap-2 border-t pt-2.5 pb-4 sm:-bottom-5 sm:-mb-5', wide && 'flex-wrap']} role="group" aria-label="Save or discard version {drawn.round}" data-draft-bar onpointerenter={() => hold('over', true)} onpointerleave={() => hold('over', false)} onfocusin={() => hold('focus', true)} onfocusout={barOut}>
      {#if pick}
        <Button size="sm" class="shrink-0 pointer-coarse:min-h-11{goOff ? ' opacity-50' : ''}" aria-disabled={goOff || undefined} onclick={() => void goBack()}>Go back to version {pick.round}</Button>
        {@render barWords(waits ? `Off: look at version ${newest.round} first.` : `It becomes version ${(bad?.round ?? shown.round) + 1}, and your assistant is told.`)}
      {:else}
        <DraftActions {view} newer={waits || !!bad} may={() => may()} tight={!wide} bind:busy bind:asking {onedit} {ondone} />
        {@render barWords(bad ? `Off: version ${bad.round} is the current one and cannot be read.` : waits ? `Off: look at version ${newest.round} first.` : `Saves version ${shown.round}.`)}
      {/if}
    </div>
  {/if}
</section>

{#snippet barWords(words: string)}
  <span class={['text-muted-foreground text-[12.5px]', !wide && 'line-clamp-2 min-w-0 flex-1 text-[12px] leading-4']} title={wide ? undefined : words}>{words}</span>
{/snippet}

<style>
  /* The row is the target by touch (its label switches too); the switch keeps its shape. */
  .dl-follow :global([role='switch']) {
    min-height: 0;
  }
  /* What gets the focus stops above the action bar, which lies over the end of the page. */
  .dl-room :global(:is(button, select, textarea, [tabindex]):not([data-draft-bar] *)) {
    scroll-margin-bottom: calc(var(--dl-bar) + 8px);
  }
</style>
