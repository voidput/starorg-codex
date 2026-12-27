/**
 * Navigation in the in-browser mock. No JSON import here, so node can load it. Off; `&nav=on` turns
 * the plugin on, `&nav=shown` with the position on the cockpit too. Two answers from the Rust samples: Nyx I's regions, and its guild halls for every
 * other choice. Any place link reads as one region, any `x: y: z:` line as one position. The guidance
 * stands still: a destination and a line give the sample's way.
 */
import type { NavDaylight, NavDaylightRequest, NavDest, NavLive, NavSpot, NavWay } from './nav';

export interface NavSamples {
  nav_daylight?: NavDaylight;
  nav_daylight_places?: NavDaylight;
  nav_read?: NavSpot;
  nav_read_here?: NavSpot;
  nav_way?: NavWay;
  nav_live?: NavLive;
}

export function createNavMock(s: NavSamples, param: string | null, fail: (code: 'invalid', message: string) => never) {
  let on = param === 'on' || param === 'shown';
  let dest: NavDest | null = null;
  let here = false;
  let corrections: NavLive['corrections'] = [];
  const live = (): NavLive => {
    const v = s.nav_live;
    if (!on || !v) return fail('invalid', 'Navigation is off.');
    const both = !!dest && here;
    return {
      ...structuredClone(v),
      at_ms: Date.now(),
      dest: dest && { ...dest },
      dest_body_name: dest && v.dest_body_name,
      you: here && v.you ? { ...v.you, fix_ms: Date.now() - 8000 } : null,
      way: both ? v.way : null,
      near: here ? v.near : [],
      step: !dest ? 'pick' : here ? 'fly' : 'locate',
      corrections: structuredClone(corrections),
    };
  };
  return {
    get: () => on,
    set: (v: boolean) => void (on = v),
    handlers: {
      nav_daylight: ({ req }: { req: NavDaylightRequest }): NavDaylight => {
        const v = req.what === 'regions' ? s.nav_daylight : s.nav_daylight_places;
        if (!on || !v) return fail('invalid', 'Navigation is off.');
        const words = req.text.toLowerCase().split(/\s+/).filter(Boolean);
        const rows = v.rows.filter((r) => words.every((w) => `${r.name} ${r.sort} ${r.near}`.toLowerCase().includes(w)));
        return { ...structuredClone(v), what: req.what, rows: structuredClone(rows), total: rows.length };
      },
      nav_read: ({ req }: { req: { text: string; body: string } }): NavSpot => {
        const v = req.text.trim().startsWith('starorg-codex://nav/') ? s.nav_read : /x:.*y:.*z:/.test(req.text) ? s.nav_read_here : undefined;
        if (!on || !v) return fail('invalid', on ? 'This is neither a place link nor a /showlocation line.' : 'Navigation is off.');
        return structuredClone(v);
      },
      nav_live: live,
      nav_go: ({ req }: { req: { dest: NavDest | null } }): NavLive => {
        dest = req.dest;
        return live();
      },
      nav_fix: ({ req }: { req: { text: string; body: string } }): NavLive => {
        if (!/x:.*y:.*z:/.test(req.text)) return fail('invalid', 'This is not a /showlocation line.');
        here = true;
        return live();
      },
      nav_here: ({ req }: { req: NavDest }): NavLive => {
        if (!here) return fail('invalid', 'Stand still at the place, type /showlocation, then press this again.');
        corrections = [{ body: req.body, body_name: 'Nyx I', degrees: 0.14 }];
        return live();
      },
      nav_forget: ({ req }: { req: { correction: string | null } }): NavLive => {
        if (req.correction === null) here = false;
        else corrections = corrections.filter((c) => c.body !== req.correction);
        return live();
      },
      nav_way: (): NavWay => (on && s.nav_way ? { ...s.nav_way } : fail('invalid', 'Navigation is off.')),
    },
  };
}
