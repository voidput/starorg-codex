/** The ids alone, for the panel parser: every page that draws a panel loads it, the names and faces (appSwitch.ts) only where a switch is drawn. */
import type { AppSwitchId } from '../contract/appSwitches.ts';

/** The app's own switches, and `page_follow`, which is this window's and never leaves it. */
export const SWITCH_IDS = ['telemetry', 'alert_sounds', 'game_overlay', 'stream_overlay', 'relay', 'page_follow', 'plugin_bridge', 'plugin_joysticks', 'plugin_nav', 'plugin_trades', 'plugin_settings_backup', 'plugin_dumpers'] as const satisfies readonly (AppSwitchId | 'page_follow')[];
export type SwitchId = (typeof SWITCH_IDS)[number];
