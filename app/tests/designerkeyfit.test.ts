// No key name on a built-in design is cut or drawn under 11 px at the sizes the app ships: the Live
// page's "Shown here" cockpit at 1440x900, a display window on a 2560x720 or a 1920x480 strip, and a
// phone at 390x844. Computed, not rendered: each page's form for the frame (shapes.ts), each panel's
// keys on their tile (`keyCells`, the same sizes the 44 px touch check reads), each key's face sized
// by `keyFit` (keys.ts), as KeyFace.svelte does. A browser check of the same is the shots in
// scripts/render-builtins.cjs --strict.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { PAGE_ROWS } from '../src/lib/designer/designs.ts';
import { FACE_WIDTH, pageHeight } from '../src/lib/designer/fit.ts';
import { keyFit, keyName } from '../src/lib/designer/keys.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';
import { isBare, type Element } from '../src/lib/designer/panel.ts';
import { SHAPES, keyCells, nearestShape, shapeOf } from '../src/lib/designer/shapes.ts';
import { humanName } from '../src/lib/telemetry.ts';

/**
 * The page each shipped frame gives a design (CSS px), measured on the mock: a display window's own
 * bar (48) and its page bar (60, the page's name when there is one page); the Live page's frame is 1166 by 456
 * at 1440x900 with its tabs inside (`liveFrameHeight`, 74 px of them).
 */
const FRAMES: Readonly<Record<string, (pages: number) => { w: number; h: number }>> = {
  'live 1440x900': () => ({ w: 1166 - 16, h: 456 - 74 }),
  'display 2560x720': () => ({ w: 2560 - 12, h: pageHeight(2560 - 12, 720 - 48 - 60) - 12 }),
  'display 1920x480': () => ({ w: 1920 - 12, h: pageHeight(1920 - 12, 480 - 48 - 60) - 12 }),
  'phone 390x844': (n) => ({ w: 390 - 12, h: pageHeight(390 - 12, 844 - 72 - (n > 1 ? 60 : 0)) }),
};

/** A panel's body on a tile, without its title and padding (the largest any look takes), as designerbuiltins.test.ts. */
const inside = (w: number, h: number, bare = false) => ({ w: w - 24, h: h - (bare ? 4 : 44) });
const GAP = 8;
/**
 * A key face's own inset and the key's 1 px edge (controls.css `.cp-kf-in`): 5 px by 8 px, and 2 by
 * 4 on a key 44 px high or less, 4 px each side on one 80 px wide or less.
 */
const face = (cw: number, ch: number, keycap = false) => {
  // The gap between the panel's elements (the look's, 8 px at most) comes off each key first.
  const [w, h] = [cw - 8, ch - 8];
  const small = w - 2 <= 80 || h - 2 <= 44;
  // A keycap's face is 2 px in (controls.css `[data-button='keycap']`): the words keep a flat key's
  // margin, but on a key 44 px high or less they come 3 px from the top and bottom instead of 2.
  if (keycap) return { w: w - 2 - (small ? 8 : 16), h: h - 2 - (h - 2 <= 44 ? 6 : 10) };
  return { w: w - 2 - (small ? 8 : 16), h: h - 2 - (h - 2 <= 44 ? 4 : 10) };
};
/** Room a bold word of `n` characters takes at 1 px (keys.ts `run`); a state word is in capitals. */
const run = (n: number, wide: number, em = 0.7) => n * em * wide;

type Named = { label: string; word: string; icon: boolean };
/** The names a key shows, with the longest state word it can carry. */
function namesOf(e: Element): Named[] {
  const own = (l: string | undefined, action: string) => l ?? keyName(humanName(action));
  switch (e.kind) {
    case 'button':
      return [{ label: own(e.label, e.action), word: e.state || e.states?.length ? 'DOWN' : '', icon: !!e.icon }];
    case 'toggle':
      return [{ label: own(e.label, e.on), word: 'OFF', icon: true }];
    case 'selector':
      return e.items.map((it) => ({ label: own(it.label, it.action), word: 'ACTIVE', icon: !!it.icon }));
    case 'page':
      return [{ label: e.label ?? e.page ?? 'Next', word: e.go === 'follow' ? 'ON' : 'HERE', icon: true }];
    default:
      return [];
  }
}

/** Where a name is cut or drawn small on a key face of `w` by `h`; null when it shows whole at 11 px or more. */
function cut(n: Named, w: number, h: number, wide: number): string | null {
  const longest = Math.max(...n.label.split(' ').map((x) => x.length));
  const fit = keyFit({ w, h, label: n.label.length, word: n.word.length, sub: 0, icon: n.icon, px: 11, wide, longest });
  if (!fit.stack) {
    const chars = n.label.length + (n.word ? n.word.length + 1 : 0);
    if (fit.label < 10.95) return `one line at ${fit.label} px`;
    // keyFit rounds a size to 0.1 px: half of that may be over by rounding alone.
    return run(chars, wide) * (fit.label - 0.05) > w ? `one line ${Math.round(run(chars, wide) * fit.label)} px in ${Math.round(w)}` : null;
  }
  if (n.label && fit.label < 10.95) return `name at ${fit.label} px`;
  if (n.word && fit.word < 10.95) return `state at ${fit.word} px`;
  const text = run(fit.two ? longest : n.label.length, wide) * fit.label;
  if (text - run(fit.two ? longest : n.label.length, wide) * 0.05 > w) return `name ${Math.round(text)} px in ${Math.round(w)}`;
  return null;
}

test('the key-face model matches what the browser draws (Live page, Full dashboard, Mode keys)', () => {
  // Measured: the Mode keys' faces are 60 by 32 px, "Flight ready" on two lines at 12.6 px.
  const fit = keyFit({ w: 60, h: 32, label: 12, word: 0, sub: 0, icon: true, px: 11, wide: 1, longest: 6 });
  assert.equal(fit.two, true);
  assert.ok(fit.label >= 11, String(fit.label));
  // At 48 px (the Mode column of seven cells) the same name fell to 9.8 px: the check sees that.
  assert.ok(cut({ label: 'ATC request', word: '', icon: true }, 48, 32, 1));
});

/** Known and still open, each with why; none now. Take one out once fixed. */
const OPEN: readonly RegExp[] = [];

/**
 * Each design twice: with flat keys, and with keycaps (`button: keycap`, StarOrg Instrument's): a
 * low keycap's words have 2 px less height, and the names must still fit at the shipped type. Both
 * in the design's own look (its face width), so this measures the keycap's inset alone; a wider
 * face (Orbitron) is a matter of its own.
 */
test('a built-in look wears keycaps, so their face is the one checked here', () => {
  assert.ok(Object.values(BUILTIN_LOOKS).some((l) => l.variants.button === 'keycap'));
});

for (const b of BUILTIN_DESIGNS) for (const keycap of [false, true]) {
  const d = b.design;
  test(`design ${d.id}${keycap ? ' with keycaps' : ''}: every key name whole, 11 px or more, at the shipped sizes`, () => {
    const look = BUILTIN_LOOKS[d.look ?? 'clean'];
    const wide = FACE_WIDTH[look?.type?.face ?? 'inter'] ?? 1;
    const bad: string[] = [];
    for (const [frame, size] of Object.entries(FRAMES)) {
      const page = size(d.pages.length);
      const want = shapeOf(page.w, page.h)!;
      for (const p of d.pages) {
        const shape = nearestShape(SHAPES.filter((s) => p.forms[s]?.length), want);
        if (!shape) continue;
        for (const it of p.forms[shape]!) {
          const panel = BUILTIN_PANELS[p.panels.find((x) => x.id === it.p)!.panel]!;
          const tile = inside((page.w / 24) * it.w - GAP, (page.h / PAGE_ROWS) * it.h - GAP, isBare(panel));
          for (const k of keyCells(panel, tile)) {
            // A display window or a phone is for touch: its keys are drawn 44 px high at least
            // (controls.css), and a cell lower than that cuts the key off at the panel's edge.
            if (!frame.startsWith('live') && k.h < 44 - 0.5 && k.el.kind !== 'wheel') bad.push(`${frame} ${p.id} ${shape} ${it.p} ${k.path}: a key cell ${Math.round(k.h)} px high`);
            const f = face(k.w, k.h, keycap);
            for (const n of namesOf(k.el as Element)) {
              const why = cut(n, f.w, f.h, wide);
              if (why) bad.push(`${frame} ${p.id} ${shape} ${it.p} "${n.label}": ${why}`);
            }
          }
        }
      }
    }
    const known = bad.filter((x) => OPEN.some((r) => r.test(x)));
    assert.deepEqual(bad.filter((x) => !known.includes(x)), []);
  });
}
