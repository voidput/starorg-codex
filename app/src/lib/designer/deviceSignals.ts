/**
 * The signals an open design reads: its panels' (built-in ones and `user`'s), its page logic's,
 * the header row's (`header`), the ship's class when it follows the maker (or the theme picked there does), the seat when a
 * panel is for some seats only, and the link. What a paired device asks the PC for
 * (components/remote/RemoteScreens.svelte). Pure; node tests (tests/remotescreens.test.ts).
 */
import type { Design } from './designs.ts';
import { signalsOf, type Panel } from './panel.ts';
import { ruleSignals } from './rules.ts';
import { signalDef } from './signals.ts';
import { THEME_MAKER, panelFor } from './viewer.ts';

export function signalsForDesign(d: Design, user: Readonly<Record<string, { panel: Panel }>>, theme: string | null = null, header: Panel | null = null): string[] {
  const out = new Set(['game.link']);
  if (d.hints.follow_maker || theme === THEME_MAKER) out.add('ship.class');
  for (const r of d.logic?.rules ?? []) ruleSignals(r.when).forEach((s) => out.add(s));
  for (const ref of new Set(d.pages.flatMap((p) => p.panels.map((x) => x.panel)))) {
    const p = panelFor(ref, user);
    if (p) signalsOf(p).forEach((s) => out.add(s));
    // A panel for some seats only reads the seat (lib/designer/seat.ts), though it binds no signal for it.
    if (p?.needs?.seat?.length) out.add('game.mode');
  }
  if (header) signalsOf(header).forEach((s) => out.add(s));
  // Only ids of this build: a design may name any number of others, the PC takes 400 at most.
  return [...out].filter((id) => signalDef(id));
}
