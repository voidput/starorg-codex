/**
 * What the main window asks when a cockpit's app switch turns on something that sends data from
 * this PC, serves it or runs for the first time (docs/plans/specs/cockpit-controls.md, 1). Pure;
 * node tests (tests/switchask.test.ts). The relay has its own question (RelayStartDialog.svelte).
 */
import type { AppSwitchId } from './contract/appSwitches.ts';
import type { ConfirmText } from './plugins.ts';

/** What the app knows about it now, for the words. */
export interface AskFacts {
  /** The plugin's own name and line; the stream overlay has none. */
  name?: string;
  description?: string;
  /** Telemetry bridge: programs may press keys through it. null: could not be read. */
  keys?: boolean | null;
}

export function switchAsk(id: AppSwitchId, f: AskFacts = {}): ConfirmText {
  const name = f.name ?? 'the stream overlay';
  const lines = ['A cockpit screen asked for this. Nothing has changed yet.'];
  if (id === 'stream_overlay') lines.push('It serves the pages of your stream overlay on this PC. Any program here, such as OBS, can read what they show; other computers cannot reach them.');
  else if (id === 'plugin_bridge') {
    lines.push('While it is on, any program on this PC can read your live telemetry, without a password. Other computers cannot reach it.');
    if (f.keys) lines.push('Key presses are allowed: programs on this PC can also press the game keys you approved.');
    if (f.keys === null) lines.push('Whether programs may also press game keys could not be read. Look at Key presses on its page first.');
  } else if (id === 'plugin_dumpers') lines.push('It marks the blueprints you own on LIVE as acquired in your account on dumpers-repo.com, a community site that StarOrg does not run. Nothing is sent until your key is saved.');
  else if (f.description) lines.push(f.description);
  return { title: `Turn on ${name}?`, lines, confirm: 'Turn on' };
}
