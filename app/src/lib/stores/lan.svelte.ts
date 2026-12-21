/**
 * Whether LAN view is part of this build (docs/plans/specs/telemetry-lan-view.md): `lan_status`
 * says `available` only in a build with the app's `lan` cargo feature, never a shipped one. The
 * Settings rail's "LAN view" child, its search entries and its card show only then. A build
 * answers the same forever, so one read is enough; the card (LanDevSection) polls on its own.
 */
import { lanApi } from '@/lib/contract/lan';

class LanAvailability {
  /** False until `lan_status` says otherwise (and on any error). */
  available = $state(false);
  private asked = false;

  /** Reads `lan_status` once per window. */
  ensure(): void {
    if (this.asked) return;
    this.asked = true;
    lanApi
      .status()
      .then((s) => (this.available = !!s.available))
      .catch(() => {});
  }
}

export const lan = new LanAvailability();
