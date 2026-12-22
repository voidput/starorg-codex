/**
 * Update check wording and banner rules (docs/updates.md). Pure functions over UpdateStatus,
 * so they run under `node --test` without a browser.
 */
import type { ReleaseView, UpdateStatus } from './contract/types';

/** The release the banner offers, or null: switch on, a newer version, not skipped, not
 *  dismissed this session. */
export function bannerRelease(s: UpdateStatus | null, dismissed: string | null = null): ReleaseView | null {
  if (!s?.enabled || storeManaged(s) || s.check.state !== 'available') return null;
  const r = s.check.release;
  if (r.version === s.skipped_version || r.version === dismissed) return null;
  return r;
}

/** The Microsoft Store build: never asks GitHub and installs nothing. With the same switch it asks
 *  the Microsoft Store, through Windows, whether an update is waiting; the banner and Settings
 *  then offer "Open Microsoft Store". The plain note comes from Rust as `install_note`. */
export function storeManaged(s: Pick<UpdateStatus, 'install'> | null): boolean {
  return s?.install === 'store';
}

/** What the banner's X stores in `dismissed` for the Store banner (the Store gives no version). */
export const STORE_DISMISSED = 'microsoft-store';

/** Store build: show "An update is waiting in the Microsoft Store." (switch on, the Store said so,
 *  not closed this session). */
export function storeBanner(s: UpdateStatus | null, dismissed: string | null = null): boolean {
  return !!s?.enabled && storeManaged(s) && s.check.state === 'store-update' && dismissed !== STORE_DISMISSED;
}

export const STORE_WAITING = 'An update is waiting in the Microsoft Store.';

export function bannerTitle(r: ReleaseView): string {
  return `StarOrg Codex ${r.version} is available${r.prerelease ? ' (pre-release)' : ''}`;
}

/** One line for Settings -> Online and privacy under "Check for updates". */
export function checkLine(s: UpdateStatus): { tone: 'muted' | 'success' | 'info' | 'warning'; text: string } {
  if (!s.enabled) return { tone: 'muted', text: 'Off. Nothing is requested.' };
  if (storeManaged(s)) {
    // The Store gives no version number; "could not tell" is the plain note, never an error.
    if (s.check.state === 'store-update') return { tone: 'info', text: STORE_WAITING };
    if (s.check.state === 'up-to-date') return { tone: 'success', text: 'Up to date (Microsoft Store).' };
    return { tone: 'muted', text: s.install_note || 'Updates come from the Microsoft Store.' };
  }
  switch (s.check.state) {
    case 'not-checked':
      return { tone: 'muted', text: 'Not checked yet.' };
    case 'up-to-date':
      return { tone: 'success', text: `Up to date (${s.current_version}).` };
    case 'available': {
      const r = s.check.release;
      const skipped = r.version === s.skipped_version ? ' You chose to skip it.' : '';
      return { tone: 'info', text: `${r.version} is available (this is ${s.current_version}).${skipped}` };
    }
    case 'failed':
      // Not alarming: the app works the same without an answer.
      return { tone: 'warning', text: s.check.message };
    case 'store-update':
      // Only a Store build gets this answer (handled above).
      return { tone: 'muted', text: 'Not checked yet.' };
  }
}

/** What "Check for updates" sends, for the switch hint. */
export function requestHint(repo: string): string {
  return `When the app starts (at most once a day) and when you press Check now: one request to api.github.com for the releases of ${repo}. It sends only "StarOrg-Codex/<version>" as its user agent: no account, token or install id.`;
}

/** What "Check for updates" does in the Microsoft Store build, for the switch hint. */
export const STORE_REQUEST_HINT =
  'When the app starts (at most once a day, and once more right after the app was updated) and when you press Check now: the app asks Windows whether the Microsoft Store has an update waiting for it. It never contacts GitHub. What Windows and the Store send is up to them; the app adds nothing of its own. Nothing is downloaded or installed by the app.';

/** Settings switch for the update check: the save must land before the check or status
 *  read, because Rust reads the switch from app.json and each IPC call runs on its own
 *  thread (a check sent alongside the save could see the old value). Nothing runs after a
 *  failed save. */
export async function applyUpdateSwitch(
  on: boolean,
  io: { save: (on: boolean) => Promise<boolean>; check: () => Promise<void>; refresh: () => Promise<void> },
): Promise<void> {
  if (!(await io.save(on))) return;
  if (on) await io.check();
  else await io.refresh();
}
