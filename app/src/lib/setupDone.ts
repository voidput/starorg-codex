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

/** The first setup was closed with "Set up later": it does not open by itself any more. Not done:
 * Home and Settings go on with it where it was left. */
export const SETUP_LATER_KEY = 'starorg.setup.later';

export function markSetupLater(): void {
  try {
    localStorage.setItem(SETUP_LATER_KEY, '1');
  } catch {
    /* storage blocked: it opens again next time */
  }
}

/** Whether setup opens by itself at the app's start. */
export function setupOpensItself(firstRun: boolean): boolean {
  if (!firstRun || setupDone()) return false;
  try {
    return localStorage.getItem(SETUP_LATER_KEY) !== '1';
  } catch {
    return true;
  }
}
