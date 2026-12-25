/**
 * LAN view's state, shared by every place that shows it (docs/plans/specs/telemetry-lan-view.md):
 * the LAN view card (LanSection), the "Pair a device" drawer (PairDrawer) and its pairing
 * panel (PairingPanel), and the privacy lines that must not say "Nothing leaves this PC" while
 * paired devices can view the live data (`sharing`).
 *
 * `lan_status` says `available` only in a build with the app's `lan` cargo feature (every
 * shipped one). The Settings rail's "LAN view" child, its search entries, its card and the
 * "Pair a device" buttons show only then. `ensure()` reads it once; `watch()` keeps `status`
 * fresh (every 2 s and on each `lan` event) while at least one view needs it, and stops asking
 * in a build without LAN view, which answers the same forever. One status, one QR code and one
 * error for all of them: nothing is copied per view.
 */
import { api, toContractError } from '@/lib/contract/client';
import { lanApi, type LanSettings, type LanStatus } from '@/lib/contract/lan';
import { lanQrSrc } from '@/lib/lanQr';
import { lanSharing } from '@/lib/lanView';

class LanView {
  /** False until `lan_status` says otherwise (and on any error). */
  available = $state(false);
  /** The last `lan_status` (or a change's answer); null until read. */
  status = $state<LanStatus | null>(null);
  /** The open window's QR code, with the URL it was drawn for (never an old window's). */
  qr = $state<{ url: string; src: string } | null>(null);
  /** The last refused change's message; cleared by the next change. */
  error = $state<string | null>(null);
  /**
   * A Remove the app refused, or did only in memory (the list could not be saved: the device
   * comes back after a restart). Shown beside the device list (LanSection), not as `error`, so
   * it is there in every layout and announced once; cleared by the next change.
   */
  removeError = $state<string | null>(null);
  /** Paired devices on the network can view the live data now. */
  sharing = $derived(lanSharing(this.status));

  private asked = false;
  private watchers = 0;
  private stopPolling: (() => void) | null = null;
  private qrFor: string | null = null;

  /** Reads `lan_status` once per window (availability; `watch` keeps it fresh). */
  ensure(): void {
    if (this.asked) return;
    this.asked = true;
    void this.read();
  }

  /** `lan_status` as it is now; null when it cannot be read. */
  refresh(): Promise<LanStatus | null> {
    this.asked = true;
    return this.read();
  }

  /** Keeps `status` fresh until the returned function is called (counted: several views may watch). */
  watch(): () => void {
    this.asked = true;
    this.watchers++;
    if (this.watchers === 1) this.start();
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.watchers--;
      if (this.watchers === 0) {
        this.stopPolling?.();
        this.stopPolling = null;
      }
    };
  }

  private read(): Promise<LanStatus | null> {
    return lanApi
      .status()
      .then((s) => (this.apply(s), s))
      .catch(() => null);
  }

  private start() {
    let stale = false;
    const read = () =>
      void this.read().then((s) => {
        // A build without LAN view (`--no-default-features`) answers the same forever: stop asking.
        if (!stale && s && !s.available) clearInterval(id);
      });
    read();
    const id = setInterval(read, 2000);
    const off = api.onLan(() => read());
    this.stopPolling = () => {
      stale = true;
      clearInterval(id);
      void off.then((f) => f());
    };
  }

  private apply(s: LanStatus) {
    this.status = s;
    this.available = !!s.available;
    this.syncQr(s.pairing?.url ?? null);
  }

  /** Asks for the QR code once per pairing window (a new window: a new secret, a new code). */
  private syncQr(url: string | null) {
    if (url === this.qrFor) return;
    this.qrFor = url;
    this.qr = null;
    if (!url) return;
    lanApi
      .pairQr()
      .then((q) => {
        if (this.qrFor === url && q) this.qr = { url, src: lanQrSrc(q) };
      })
      .catch(() => {});
  }

  /** Runs a change; its answer is the new status. False (and `error` set) when refused. */
  async run(p: Promise<LanStatus>): Promise<boolean> {
    this.error = null;
    this.removeError = null;
    try {
      this.apply(await p);
      return true;
    } catch (e) {
      this.error = toContractError(e).message;
      return false;
    }
  }

  configure(settings: LanSettings) {
    return this.run(lanApi.configure(settings));
  }

  /** Opens a pairing window unless one is open or LAN view is not listening (nothing to pair with). */
  async beginPairing(): Promise<void> {
    const s = this.status ?? (await this.read());
    if (!s || s.state !== 'listening' || s.pairing || s.request) return;
    await this.run(lanApi.pairBegin());
  }

  /** "New code": a fresh window in one step (the old code stops working at once). */
  renewPairing() {
    return this.run(lanApi.pairRenew());
  }

  /** Closes the open window; with none open, the PC stops showing how the last one ended. */
  cancelPairing() {
    return this.run(lanApi.pairCancel());
  }

  decide(request: string, accept: boolean, screens = false) {
    return this.run(lanApi.decide(request, accept, screens));
  }

  /** Remove a device. Refused (or removed only in memory): `removeError`, and the list is read again. */
  async remove(id: string): Promise<boolean> {
    const ok = await this.run(lanApi.remove(id));
    if (!ok) {
      this.removeError = this.error;
      this.error = null;
      void this.read();
    }
    return ok;
  }

  rename(id: string, name: string) {
    return this.run(lanApi.rename(id, name));
  }

  /** "Allow actions" for one device (the card asks before turning it on). */
  allowActions(id: string, on: boolean) {
    return this.run(lanApi.allowActions(id, on));
  }

  screens(id: string, on: boolean) {
    return this.run(lanApi.screens(id, on));
  }

  /** The cockpit screen of one device (null: it chooses); the same one again opens it there again. */
  deviceScreen(id: string, screen: string | null) {
    return this.run(lanApi.deviceScreen(id, screen));
  }

  clear() {
    return this.run(lanApi.clear());
  }
}

export const lan = new LanView();
