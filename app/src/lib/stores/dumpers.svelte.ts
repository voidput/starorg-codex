/**
 * The Dumper's Repo upload in the window, one copy for its two places: the plugin's own page
 * (Settings > Add-ons > Plugins > Dumper's Repo) and its card on Blueprints. Both show the same
 * key status, Sync now and last result. The key is never here: the backend keeps it and says
 * only whether one is saved (docs/plans/specs/dumpers-repo-upload.md).
 */
import { api, toContractError } from '@/lib/contract/client';
import type { DumpersStatus, DumpersSyncReport } from '@/lib/contract/types';
import { dumpersReportText } from '@/lib/dumpers';
import { toast } from './toast.svelte';

class DumpersState {
  status = $state.raw<DumpersStatus | null>(null);
  /** The last Sync now of this run of the app. */
  report = $state.raw<DumpersSyncReport | null>(null);
  saving = $state(false);
  syncing = $state(false);

  /** Read the status again (a page opened, or the plugin went on). */
  async load(): Promise<void> {
    try {
      this.status = await api.dumpersStatus();
    } catch {
      this.status = null;
    }
  }

  /** Save the key, or remove it (`null`). A new key starts the upload record over. */
  async saveKey(value: string | null): Promise<boolean> {
    this.saving = true;
    try {
      this.status = await api.setDumpersKey(value);
      this.report = null;
      toast('success', value ? "Dumper's Repo key saved" : "Dumper's Repo key removed");
      return true;
    } catch (e) {
      this.status = await api.dumpersStatus().catch(() => this.status);
      toast('error', value ? 'Key not saved' : 'Key not removed', toContractError(e).message);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async syncNow(): Promise<void> {
    if (this.syncing) return;
    this.syncing = true;
    try {
      const r = await api.dumpersSync();
      this.report = r;
      this.status = r.status;
      toast('success', dumpersReportText(r));
    } catch (e) {
      this.status = await api.dumpersStatus().catch(() => this.status);
      toast('error', 'Upload stopped', toContractError(e).message);
    } finally {
      this.syncing = false;
    }
  }
}

export const dumpers = new DumpersState();
