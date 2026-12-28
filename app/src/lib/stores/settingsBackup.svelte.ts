/**
 * The one restore dialog of Settings backup (components/backups/SettingsRestoreDialog.svelte,
 * mounted once in App.svelte): the Backups screen, Joysticks and a toast's "Undo" ask for it here.
 * `rev` goes up after every write, so the lists read again.
 */
import type { SettingsCopyRef } from '@/lib/contract/types';

export interface RestoreAsk {
  from: SettingsCopyRef;
  /** The channel it goes into. */
  into: string;
  /** Only these files at first (paths of the copy, any case); null: all of them. */
  only: string[] | null;
  /** Show the ticks open: "Choose files…". */
  choose: boolean;
  /** One more line to read, for example the cause Joystick slots found. */
  note: string | null;
}

class SettingsBackupState {
  ask = $state.raw<RestoreAsk | null>(null);
  rev = $state(0);
  /** The view of the Backups screen. */
  view = $state<'text' | 'settings'>('text');

  restore(from: SettingsCopyRef, more: Partial<Omit<RestoreAsk, 'from'>> = {}): void {
    this.ask = { from, into: from.channel.channel, only: null, choose: false, note: null, ...more };
  }

  close(): void {
    this.ask = null;
  }

  changed(): void {
    this.rev++;
  }
}

export const settingsBackup = new SettingsBackupState();
