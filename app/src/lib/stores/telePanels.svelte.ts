/**
 * The Live telemetry page's quick settings drawer (QuickSettingsDrawer.svelte): open or closed,
 * kept while the app runs. Only one side drawer shows at a time: TelemetryScreen closes the
 * relay drawer when this one opens, and the other way round.
 */
class TelePanels {
  quickOpen = $state(false);
}

export const telePanels = new TelePanels();
