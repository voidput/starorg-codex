/**
 * The start of patch repos at app start (spec patch-repos, Settings and storage): with
 * "Download text fixes from patch repositories" on (the default, also for people updating from a
 * version without it), a one-time notice before the first check, with a way to the switch
 * (Settings -> Online and privacy); then a background check of the repos that are due. With the switch
 * off nothing is requested; on a first run the setup wizard names the switch instead. The order
 * is in patchrepos.ts (`startPatchRepos`).
 */
import { api } from '@/lib/contract/client';
import { startPatchRepos } from '@/lib/patchrepos';
import { app } from '@/lib/stores/app.svelte';
import { toast } from '@/lib/stores/toast.svelte';

export const NOTICE_KEY = 'starorg.patchReposNotice.v1';

function seen(): boolean {
  try {
    return localStorage.getItem(NOTICE_KEY) === '1';
  } catch {
    return false;
  }
}

function markSeen(): void {
  try {
    localStorage.setItem(NOTICE_KEY, '1');
  } catch {
    // Private storage off: the notice may show again next run, which is harmless.
  }
}

/** Call once, after settings are read. */
export function patchReposAtStart(): void {
  startPatchRepos(app.settings?.patch_repos?.download ?? true, !!app.overview?.first_run, {
    seen,
    markSeen,
    notify: () => {
      toast(
        'info',
        'Text fixes now come from GitHub',
        'The app checks github.com for fixes between releases. It sends nothing about you. You can turn this off in Settings.',
        {
          label: 'Settings',
          run: () => {
            app.settingsSection = 'network';
            app.go('settings');
          },
        },
      );
    },
    check: () => api.checkPatchRepos({ key: null, reason: 'start' }),
  });
}
