/**
 * The live data pages' side drawers: the quick settings drawer (QuickSettingsDrawer.svelte, Live
 * telemetry) and the "Pair a device" drawer (PairDrawer.svelte, Live telemetry and Sharing), open
 * or closed, kept while the app runs. Only one side drawer shows at a time: the screen that
 * mounts them closes the others (the relay drawer, `relay.panelOpen`, included) when one opens.
 */
class TelePanels {
  quickOpen = $state(false);
  pairOpen = $state(false);
}

export const telePanels = new TelePanels();
