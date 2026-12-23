/**
 * The stream overlay's state in the app window (docs/plans/specs/obs-overlay.md): the card on
 * COCKPIT > Sharing and Settings > Live telemetry (OverlaySection) and the Live page's
 * Telemetry settings drawer (QuickSettingsPanel). `overlay_status` says `available` only in a build with
 * the app's `overlay` cargo feature (every shipped one). `watch()` keeps `status` fresh every
 * 2 s while the card shows, and stops asking in a build without it (which answers the same
 * forever). Polls and changes are numbered (`AnswerOrder`): an older answer never overwrites
 * a newer one.
 */
import { toContractError } from '@/lib/contract/client';
import { overlayApi, type OverlayStatus, type OverlayViewUpdate } from '@/lib/contract/overlay';
import { AnswerOrder } from '@/lib/overlayCard';

class OverlayView {
  available = $state(false);
  status = $state<OverlayStatus | null>(null);
  /** The last refused change's message; cleared by the next change. */
  error = $state<string | null>(null);

  private watchers = 0;
  private stop: (() => void) | null = null;
  /** Polls and changes are numbered; an older answer never overwrites a newer one. */
  private order = new AnswerOrder();

  watch(): () => void {
    this.watchers++;
    if (this.watchers === 1) this.start();
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.watchers--;
      if (this.watchers === 0) {
        this.stop?.();
        this.stop = null;
      }
    };
  }

  private read(): Promise<OverlayStatus | null> {
    const n = this.order.next();
    return overlayApi
      .status()
      .then((s) => (this.apply(s, n), s))
      .catch(() => null);
  }

  private start() {
    let stale = false;
    const read = () =>
      void this.read().then((s) => {
        if (!stale && s && !s.available) clearInterval(id);
      });
    read();
    const id = setInterval(read, 2000);
    this.stop = () => {
      stale = true;
      clearInterval(id);
    };
  }

  /** Applies answer `n` unless a newer request's answer is already shown. */
  private apply(s: OverlayStatus, n: number) {
    if (!this.order.accept(n)) return;
    this.status = s;
    this.available = !!s.available;
  }

  async run(p: Promise<OverlayStatus>): Promise<boolean> {
    const n = this.order.next();
    this.error = null;
    try {
      this.apply(await p, n);
      return true;
    } catch (e) {
      this.error = toContractError(e).message;
      return false;
    }
  }

  /**
   * Copies an overlay's URL (or its size) to the clipboard; false, with `error` set, when the
   * clipboard refused. The card and the Telemetry settings drawer copy through here.
   */
  async copy(text: string): Promise<boolean> {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      this.error = 'Could not copy; select the text and copy it yourself.';
      return false;
    }
  }

  configure(enabled: boolean, port: number) {
    return this.run(overlayApi.configure(enabled, port));
  }
  update(req: OverlayViewUpdate) {
    return this.run(overlayApi.update(req));
  }
  duplicate(from: string, to: string) {
    return this.run(overlayApi.duplicate(from, to));
  }
  reset(id: string) {
    return this.run(overlayApi.reset(id));
  }
  sample(on: boolean) {
    return this.run(overlayApi.sample(on));
  }
  testAlert(id: string | null) {
    return this.run(overlayApi.testAlert(id));
  }
}

export const overlay = new OverlayView();
