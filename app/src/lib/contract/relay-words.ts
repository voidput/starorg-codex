/**
 * Words of the relay contract that the app and the browser mock both say. No imports of values, so
 * node loads it.
 */
import type { RelayHelpOff } from './relay';

/** Why the Need help key cannot call now, in words (contract/relay.rs `HelpOff::words`, shorter). */
export const HELP_OFF: Readonly<Record<RelayHelpOff, string>> = {
  not_sharing: 'Start sharing to call for help',
  blocked: 'Sharing is on but sends nothing now',
  not_connected: 'Not connected to your room',
  sign_in: 'Sign in to the relay again to call for help',
  replaced: 'Another connection with your account took over',
  refused: 'The relay refused the connection',
  unsupported: 'This relay does not carry calls for help',
  no_plugin: 'Needs the Telemetry relay plugin',
};
