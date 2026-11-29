/**
 * The start of patch repos at app start (spec patch-repos, Settings and storage): with
 * "Download patches from patch repositories" on (the default, also for people updating from a
 * version without it), a one-time notice before the first check, with a way to the switch
 * (Settings -> Network); then a background check of the repos that are due. With the switch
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
        'warning',
        'Text fixes may now be downloaded from GitHub',
        'New fixes for the game\'s text come from the official repository on github.com between app releases (the request names only the repository). Repositories you add are asked too. Turn this off in Settings → Network; patches already downloaded keep applying.',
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
