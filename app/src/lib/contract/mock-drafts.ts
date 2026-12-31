/**
 * An assistant's drafts in the in-browser mock (contract/design_drafts.rs), for renders:
 * `&drafts=new` (a new design), `tabs` (it with three panels in one place), `change` (of the demo design, with `&designer=demo`), `danger`
 * (with a dangerous and a relabelled button), `panel`, `overlay` (a new stream overlay), `unreadable`, `round` (a second round
 * arrives after a moment), `twice` (a second change comes once the first is saved), `many`, `crowded`; each turns the switch on. Synthetic documents only.
 */
import type * as C from './cockpit';
import type * as D from './designDrafts';
import { BUILTIN_OVERLAYS } from '../designer/builtins/overlays.ts';
import { exportDesign, exportOverlay, exportPanel } from '../designer/share.ts';
import { designsOf, loadLayouts } from '../designer/layouts.ts';
import { demoCockpitDoc } from './mock-cockpit.ts';
import { createLiveDraftsMock } from './mock-draft-live.ts';

type Doc = { name: string; panels: Record<string, any>[]; layouts: Record<string, any>[] };

const demo = () => loadLayouts({ doc: demoCockpitDoc(), state: 'ok' });

function document(kind: 'new' | 'change' | 'danger'): Doc {
  const l = demo();
  const d = designsOf(l).designs[0]!;
  const doc = JSON.parse(exportDesign(d, '2.1.0', (id) => l.panels[id]?.panel ?? null, (id) => l.looks[id] ?? null).text) as Doc;
  const [first] = doc.layouts[0]!.pages;
  if (kind === 'change') {
    first.panels[2].panel = 'builtin-shields';
    doc.panels[0]!.elements[0].label = 'Speed now';
    doc.panels[0]!.elements[1].signal = 'ship.fuel.hydrogen';
    doc.panels[0]!.elements[1].format = 'percent';
    doc.panels[0]!.elements[1].label = 'Hydrogen';
    doc.layouts[0]!.hints.look = 'ops';
  } else {
    doc.name = doc.layouts[0]!.name = 'Mining run';
    doc.layouts[0]!.hints.look = 'maker-drake';
    doc.panels[0]!.name = doc.panels[0]!.title = 'Rock face';
  }
  if (kind === 'danger') {
    doc.panels[0]!.elements[3].action = 'v_self_destruct';
    doc.panels[0]!.elements[2] = { kind: 'button', at: [0, 9, 12, 8], action: 'v_invoke_ping', label: 'Gear' };
    doc.panels[0]!.elements[1].signal = 'identity.handle';
    doc.panels[0]!.elements[4] = { kind: 'hologram', at: [0, 17, 24, 7] };
  }
  return doc;
}

export function createDraftsMock(mode: string | null, save: (req: C.CockpitLayoutsSave) => C.CockpitLayoutsView) {
  let on = mode !== null;
  let drafts: D.DesignDraft[] = [];
  let pictures: D.DesignPicture[] = [];
  const answers: D.DesignPictureAnswer[] = [];
  const listeners = new Set<() => void>();
  const changed = () => {
    live.follow();
    setTimeout(() => listeners.forEach((f) => f()), 0);
  };
  const now = Math.floor(Date.now() / 1000);
  const add = (n: number, document: unknown, more: Partial<D.DesignDraft> = {}) => {
    const d: D.DesignDraft = { id: `draft-${n.toString(16).padStart(16, '0')}`, kind: 'design', name: (document as Doc).name ?? 'Draft', created: now - 600 + n, updated: now - 240, round: 1, restored: null, rounds: [], comments: { open: 0, seen: 0, answered: 0 }, waiting: false, replaces: null, own: {}, answered: false, document: document as never, ...more };
    const before = drafts.find((x) => x.id === d.id);
    if (before) live.keep(before);
    drafts = [...drafts.filter((x) => x !== before), d];
  };
  // The comments, earlier rounds and the display (mock-draft-live.ts), over the drafts here.
  const live = createLiveDraftsMock({
    find: (id) => (on ? drafts.find((d) => d.id === id) : undefined),
    replace(d) {
      drafts = drafts.map((x) => (x.id === d.id ? d : x));
      changed();
    },
  });
  const change = { replaces: { id: 'design-demo0001', rev: 1 }, own: { u0: 'panel-demo0001' } };
  if (mode === 'new' || mode === 'round' || mode === 'many') add(1, document('new'));
  if (mode === 'change' || mode === 'many' || mode === 'twice') add(2, document('change'), { ...change, round: 3 });
  if (mode === 'danger') add(3, document('danger'));
  if (mode === 'tabs') {
    // Three panels in the first place; the last is the draft's own.
    const d = document('new');
    d.panels.push({ ...structuredClone(d.panels[0]!), name: 'Second face', title: 'Second face' });
    d.layouts[0]!.pages[0].panels[0].tabs = ['builtin-fuel', `u${d.panels.length - 1}`];
    add(8, d);
  }
  if (mode === 'panel' || mode === 'many') add(4, JSON.parse(exportPanel(demo().panels['panel-demo0001']!.panel, '2.1.0').text), { kind: 'panel' });
  if (mode === 'overlay') add(7, JSON.parse(exportOverlay({ ...BUILTIN_OVERLAYS[1]!.design, name: 'Friday stream' }, '2.1.0', () => null, () => null).text), { kind: 'overlay' });
  if (mode === 'unreadable') add(5, { format: 'starorg-codex-layout', version: 7, kind: 'mfd', name: 'From the future' });
  if (mode === 'round') setTimeout(() => (add(1, { ...document('new'), name: 'Mining run 2' }, { round: 2 }), changed()), 2500);
  const find = (id: string, round: number) => (on ? drafts.find((d) => d.id === id && d.round === round) : undefined);
  const handlers = {
    design_drafts_get: (): D.DesignDraftsView => (on ? { on, too_many: mode === 'crowded', drafts: structuredClone(drafts.map(live.view)), pictures: structuredClone(pictures) } : { on, too_many: false, drafts: [], pictures: [] }),
    design_draft_answer: ({ req }: { req: D.DesignDraftAnswer }): boolean => {
      const d = find(req.id, req.round);
      if (!d) return false;
      if (req.state === 'discarded') {
        drafts = drafts.filter((x) => x !== d);
        changed();
      } else d.answered = true;
      return true;
    },
    design_draft_save: ({ req }: { req: D.DesignDraftSave }): C.CockpitLayoutsView | null => {
      const d = find(req.id, req.round);
      if (!d) return null;
      const v = save(req.save);
      drafts = drafts.filter((x) => x !== d);
      if (mode === 'twice' && d.id.endsWith('2')) {
        const next = document('change');
        next.panels[0]!.elements[0].label = 'Speed again';
        add(6, next, { ...change, replaces: { ...change.replaces, rev: v.doc.rev } });
      }
      changed();
      return v;
    },
    design_picture_answer: ({ req }: { req: D.DesignPictureAnswer }): boolean => {
      const n = pictures.length;
      pictures = pictures.filter((p) => p.id !== req.id);
      if (n !== pictures.length) answers.push(req);
      return n !== pictures.length;
    },
    ...live.handlers,
  };
  return {
    handlers,
    /** Pictures answered so far, and a way to ask for one (the render script). */
    answers,
    ask(p: D.DesignPicture) {
      pictures = [...pictures, p];
      changed();
    },
    /** The assistant hands in the next round of a draft, reads, answers and waits (scripts, `live`). */
    live,
    round(id: string, document: unknown) {
      const d = drafts.find((x) => x.id === id);
      if (!d) return;
      live.keep(d);
      drafts = drafts.map((x) => (x === d ? { ...d, name: (document as Doc).name ?? d.name, round: d.round + 1, restored: null, updated: Math.floor(Date.now() / 1000), answered: false, document: document as never } : x));
      changed();
    },
    onComments: live.onComments,
    onDisplay: live.onDisplay,
    isOn: () => on,
    setOn(v: boolean) {
      on = v;
      changed();
    },
    onChange(cb: () => void) {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  };
}
