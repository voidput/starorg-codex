/** Setup was finished once on this PC (localStorage), also when no channel's game text was set up. */
export const SETUP_DONE_KEY = 'starorg.setup.done';

export function setupDone(): boolean {
  try {
    return localStorage.getItem(SETUP_DONE_KEY) === '1';
  } catch {
    return false;
  }
}

export function markSetupDone(): void {
  try {
    localStorage.setItem(SETUP_DONE_KEY, '1');
  } catch {
    /* storage blocked: setup is offered again next time */
  }
}
