/** The one-time offer of setup on Home (lib/setupOffer.ts): whether it shows, and closing it for good. */
import { setupDone } from '@/lib/setupDone';
import { SETUP_OFFER_KEY, setupOfferAtStart } from '@/lib/setupOffer';

class SetupOffer {
  show = $state(false);

  /** Once at app start. `firstRun`: nothing is set up yet; null when that could not be read. */
  start(firstRun: boolean | null): void {
    let seen = false;
    try {
      seen = localStorage.getItem(SETUP_OFFER_KEY) === '1';
    } catch {
      seen = true; // Storage blocked: closing could not be kept, so it never shows.
    }
    const what = setupOfferAtStart(firstRun, setupDone(), seen);
    if (what === 'show') this.show = true;
    else if (what === 'mark') this.mark();
  }

  /** Closed, or setup was opened: it does not come back. */
  close(): void {
    if (!this.show) return;
    this.show = false;
    this.mark();
  }

  private mark(): void {
    try {
      localStorage.setItem(SETUP_OFFER_KEY, '1');
    } catch {
      /* storage blocked */
    }
  }
}

export const setupOffer = new SetupOffer();
