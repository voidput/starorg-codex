/**
 * The telemetry bridge's state (docs/telemetry-bridge.md), shared by Settings -> Add-ons -> Telemetry bridge
 * -> Bridge (BridgeSection.svelte) and the Live telemetry page's quick settings
 * (QuickSettingsPanel.svelte), so both show the same switch and save through the same calls.
 *
 * While either is shown it reads the status every two seconds ([`watch`], counted: two views
 * share one poll). `save` and `saveKeys` change the bridge and its key presses, with the same
 * toasts wherever they are called from.
 */
import { toContractError } from '@/lib/contract/client';
import { telemetryApi, type TelemetryBridgeStatus } from '@/lib/contract/telemetry';
import { toast } from './toast.svelte';

export const BRIDGE_POLL_MS = 2000;

class BridgeState {
  st = $state<TelemetryBridgeStatus | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);

  private watchers = 0;
  private timer: ReturnType<typeof setInterval> | null = null;
  /** Bumped by each change, so a poll asked before it never replaces its answer. */
  private seq = 0;

  private async read(): Promise<void> {
    const at = this.seq;
    try {
      const s = await telemetryApi.bridgeStatus();
      if (at === this.seq && this.watchers > 0) this.st = s;
    } catch (e) {
      if (this.watchers > 0) this.error = toContractError(e).message;
    }
  }

  /** Read now and every two seconds until the returned function is called (once per view). */
  watch(): () => void {
    this.watchers++;
    if (this.watchers === 1) {
      void this.read();
      this.timer = setInterval(() => void this.read(), BRIDGE_POLL_MS);
    }
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.watchers--;
      if (this.watchers === 0 && this.timer) {
        clearInterval(this.timer);
        this.timer = null;
      }
    };
  }

  async save(enabled: boolean, p: number): Promise<void> {
    this.busy = true;
    this.error = null;
    this.seq++;
    try {
      const was = this.st?.settings.enabled ?? false;
      this.st = await telemetryApi.configureBridge({ enabled, port: p });
      if (enabled !== was) toast('success', enabled ? 'Telemetry bridge on' : 'Telemetry bridge off', enabled ? `Programs on this PC can read the telemetry at 127.0.0.1:${p} while Live telemetry is on.` : 'Nothing is served any more.');
    } catch (e) {
      this.error = toContractError(e).message;
    } finally {
      this.busy = false;
    }
  }

  async saveKeys(allow: boolean, approved: string[]): Promise<void> {
    this.busy = true;
    this.error = null;
    this.seq++;
    try {
      const was = this.st?.triggers.allow_triggers ?? false;
      this.st = await telemetryApi.bridgeTriggers({ allow_triggers: allow, approved });
      if (allow !== was) toast(allow ? 'warning' : 'success', allow ? 'Key presses from the bridge on' : 'Key presses from the bridge off', allow ? 'Programs on this PC can now press game keys through the bridge.' : 'Programs can only read the telemetry now.');
    } catch (e) {
      this.error = toContractError(e).message;
    } finally {
      this.busy = false;
    }
  }
}

export const bridge = new BridgeState();
