/**
 * Navigation in the in-browser mock. No JSON import here, so node can load it. Off; `&nav=on` turns
 * the plugin on. Two answers from the Rust samples: Nyx I's regions, and its guild halls for every
 * other choice. Any place link reads as one region, any `x: y: z:` line as one position.
 */
import type { NavDaylight, NavDaylightRequest, NavSpot, NavWay } from './nav';

export interface NavSamples {
  nav_daylight?: NavDaylight;
  nav_daylight_places?: NavDaylight;
  nav_read?: NavSpot;
  nav_read_here?: NavSpot;
  nav_way?: NavWay;
}

export function createNavMock(s: NavSamples, param: string | null, fail: (code: 'invalid', message: string) => never) {
  let on = param === 'on';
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
      nav_way: (): NavWay => (on && s.nav_way ? { ...s.nav_way } : fail('invalid', 'Navigation is off.')),
    },
  };
}
