/** The side drawer's measures (components/telemetry/SideDrawer.svelte). Pure. */

/** Docked beside the page from this width of the screen's area (px), else over it with a dimmed page. */
export const DRAWER_DOCK_MIN = 1100;
/** The drawer's width (px); never wider than the area. */
export const DRAWER_WIDTH = 440;

export function drawerMode(areaWidth: number): 'dock' | 'overlay' {
  return areaWidth >= DRAWER_DOCK_MIN ? 'dock' : 'overlay';
}
