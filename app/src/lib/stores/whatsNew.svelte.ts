/** The one-time "What is new in 2.0" (lib/whatsNew.ts): whether it shows, and closing it for good. */
import { WHATS_NEW_KEY, whatsNewAtStart } from '@/lib/whatsNew';

class WhatsNew {
  show = $state(false);

  /** Once at app start. `firstRun`: nothing is set up yet; null when that could not be read. */
  start(firstRun: boolean | null): void {
    let seen = false;
    try {
      seen = localStorage.getItem(WHATS_NEW_KEY) === '1';
    } catch {
      seen = true; // Storage blocked: closing could not be kept, so it never shows.
    }
    const what = whatsNewAtStart(firstRun, seen);
    if (what === 'show') this.show = true;
    else if (what === 'mark') this.mark();
  }

  close(): void {
    this.show = false;
    this.mark();
  }

  private mark(): void {
    try {
      localStorage.setItem(WHATS_NEW_KEY, '1');
    } catch {
      /* storage blocked */
    }
  }
}

export const whatsNew = new WhatsNew();
