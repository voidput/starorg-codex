/** What scripts/render-motion.cjs pushes into the stage over time (Motion.svelte reads it). Dev only. */
import type { TelemetrySignals } from '../../src/lib/contract/telemetry.ts';
import type { TeamFeed } from '../../src/lib/designer/team.ts';
import type { Card } from '../../src/lib/overlay/cards.ts';
import type { BarData } from '../../src/lib/overlay/types.ts';
import type { Panel } from '../../src/lib/designer/panel.ts';
import type { InputKind } from '../../src/lib/designer/shapes.ts';

/** What is on the stage. */
export interface Spec {
  kind: 'panel' | 'overlay';
  /** A built-in panel's id, or a panel of its own. */
  panel?: string | Panel;
  look?: string;
  /** The look's own motion set to none. */
  lookStill?: boolean;
  /** The look's motion set to this one (a look without motion of its own, filmed moving). */
  lookMotion?: 'fade' | 'slide';
  w: number;
  h: number;
  scale?: number;
  /** Over the game (`live`): the parts that move on their own stand still. */
  game?: 'live' | 'made_up' | null;
  /** On a stream: the team parts' quiet. */
  quiet?: boolean;
  performance?: boolean;
  input?: InputKind;
  /** Drawn with its keys (CustomPanel), so a wheel, a switch or a button is there to press. */
  controls?: boolean;
  /** The overlay's anim=off. */
  anim?: 'on' | 'off';
}

export const live = $state<{
  values: TelemetrySignals | null;
  team: TeamFeed | undefined;
  /** The stream overlay's parts. */
  meters: { label: string; value: number | null; low: number; kind: 'hull' | 'tank' }[];
  bar: BarData | null;
  hits: number[];
  cards: Card[];
}>({ values: null, team: undefined, meters: [], bar: null, hits: [], cards: [] });
