// Which page fits what the player is doing, for following the player between pages (on foot,
// flying, driving, travelling, mining, salvaging). Built on the stream's debounced game context
// (`telemetry.context`, from the Rust side), refined by the latest snapshot for quantum travel
// and the operator mode. Pure: the caller decides whether to follow.
import type { TelemetryContext, TelemetrySnapshot } from './contract/telemetry.ts';

export type FollowPage = 'foot' | 'ship' | 'ground' | 'quantum' | 'mining' | 'salvage';

/** Ground-type vehicles (`vehicle_type`); every other value counts as a ship. */
const GROUND = new Set(['ground', 'gravlev', 'boat']);

/**
 * The page for this context, or null to stay where the page is (no context yet, offline,
 * loading, in the menu). In a seat (pilot, gunner, crew): quantum travel first, then a mining
 * or salvage operator mode, then the vehicle kind.
 */
export function followPage(context: TelemetryContext | null | undefined, snapshot: TelemetrySnapshot | null | undefined): FollowPage | null {
  if (!context) return null;
  switch (context.mode) {
    case 'onfoot':
    case 'eva':
      return 'foot';
    case 'pilot':
    case 'gunner':
    case 'crew': {
      const qt = snapshot?.ship?.quantum?.state;
      if (qt === 'aligning' || qt === 'traveling') return 'quantum';
      const mode = snapshot?.actor.operator_mode?.toLowerCase();
      if (mode === 'mining' || mode === 'salvage') return mode;
      const kind = (context.vehicle_type ?? snapshot?.ship?.vehicle_type ?? '').toLowerCase();
      return GROUND.has(kind) ? 'ground' : 'ship';
    }
    default:
      return null;
  }
}
