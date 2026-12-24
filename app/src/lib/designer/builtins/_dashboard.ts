/** The page logic the two dashboards share (designs/dashboard.ts, designs/dashboard-phone.ts): the same page ids, the same rules. */
import type { FollowPage } from '../../followPage.ts';
import type { PageRule } from '../pageLogic.ts';
import type { Rule } from '../rules.ts';

/** A ship that flies: not a ground vehicle, whose own page keeps its warnings. */
const FLYING: Rule = { signal: 'ship.vehicle_type', is: 'ship' };
const ATTACKED: Rule = { any: [{ signal: 'alert.missile_incoming', is: true }, { signal: 'alert.missile_locked', is: true }, { signal: 'alert.hit_warning', is: true }] };

export const DASHBOARD_RULES: readonly PageRule[] = [
  { when: { all: [FLYING, ATTACKED] }, page: 'combat' },
  // On the way down the height and the gear matter, whatever the seat is set to.
  { when: { all: [FLYING, { signal: 'control.gear', is: 'DOWN' }] }, page: 'ship' },
  // NAV mode puts the guns away: guns mode counts outside it only.
  { when: { all: [FLYING, { signal: 'control.operator_mode', is: 'GUNS' }, { signal: 'control.master_mode', not: 'NAV' }] }, page: 'combat' },
];

export const DASHBOARD_FOLLOW: Readonly<Record<FollowPage, string>> = { ship: 'ship', quantum: 'quantum', mining: 'mining', salvage: 'salvage', ground: 'ground', foot: 'foot' };
