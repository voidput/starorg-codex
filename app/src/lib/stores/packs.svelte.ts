/**
 * Settings -> Add-ons -> Packs: the list, the pack being previewed, and the actions
 * (docs/plans/specs/v2-content-packs.md). One state for the Packs section, its dialogs and the
 * Add-ons summary line. `watch()` reads the list again every 2 s while the Packs section is
 * open and a folder sits in `packs/dev/`, so an edited look or panel there shows within a
 * couple of seconds; nothing is read while the page is closed.
 */
import { toContractError } from '@/lib/contract/client';
import { packsApi, type PackKind, type PackPreview, type PackRemovePlan, type PacksStatus } from '@/lib/contract/packs';

const DEV_POLL_MS = 2000;

class Packs {
  status = $state<PacksStatus | null>(null);
  /** The pack being previewed (nothing written yet). */
  preview = $state<PackPreview | null>(null);
  /** The last refused action's message; cleared by the next action. */
  error = $state<string | null>(null);
  busy = $state(false);

  private watchers = 0;
  private timer: ReturnType<typeof setInterval> | null = null;

  private asked = false;

  /** Read the list once (the sound pickers name installed packs); `load` reads it again. */
  ensure(): void {
    if (this.asked) return;
    this.asked = true;
    void this.load();
  }

  async load(): Promise<void> {
    this.asked = true;
    try {
      this.status = await packsApi.list();
    } catch (e) {
      this.error = toContractError(e).message;
    }
  }

  /** Keep the list fresh while dev folders exist; returns the stop function. */
  watch(): () => void {
    this.watchers++;
    if (this.watchers === 1) {
      void this.load();
      this.timer = setInterval(() => {
        const s = this.status;
        if (s && (s.dev.length > 0 || s.dev_errors.length > 0)) void this.load();
      }, DEV_POLL_MS);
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

  private async run<T>(f: () => Promise<T>): Promise<T | null> {
    this.error = null;
    this.busy = true;
    try {
      return await f();
    } catch (e) {
      this.error = toContractError(e).message;
      return null;
    } finally {
      this.busy = false;
    }
  }

  /** Add from a file or a folder: the dialog, then the preview. Cancelled: nothing changes. */
  async pick(folder: boolean): Promise<void> {
    const p = await this.run(() => (folder ? packsApi.previewFolder() : packsApi.previewFile()));
    if (p) this.preview = p;
  }

  /** Close the preview without installing. */
  async cancel(): Promise<void> {
    const p = this.preview;
    this.preview = null;
    if (p) await packsApi.cancelPreview(p.token).catch(() => {});
  }

  /** Install the previewed pack; throws (for the dialog) when refused. */
  async install(replace: boolean): Promise<void> {
    const p = this.preview;
    if (!p) return;
    this.busy = true;
    try {
      this.status = await packsApi.install(p.token, replace);
      this.preview = null;
      this.error = null;
    } finally {
      this.busy = false;
    }
  }

  async setKind(id: string, kind: PackKind, on: boolean): Promise<void> {
    const s = await this.run(() => packsApi.setKind(id, kind, on));
    if (s) this.status = s;
  }

  /** A new list; the one that does not read is kept beside it. Throws (for the dialog) when refused. */
  async startClean(): Promise<void> {
    this.status = await packsApi.startClean();
    this.error = null;
  }

  async removePlan(id: string): Promise<PackRemovePlan | null> {
    return this.run(() => packsApi.removePlan(id));
  }

  /** Remove; throws (for the dialog) when refused. */
  async remove(id: string): Promise<void> {
    this.status = await packsApi.remove(id);
    this.error = null;
  }
}

export const packs = new Packs();
