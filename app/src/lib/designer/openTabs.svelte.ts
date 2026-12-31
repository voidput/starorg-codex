/**
 * The tab open in each place that has several panels (placeTabs.ts), until this window closes.
 * `scope` is where the place is drawn: the window, the design and the page.
 */
const open = $state<Record<string, string>>({});
const key = (scope: string, place: string) => `${scope}|${place}`;

export const openTabs = {
  get: (scope: string, place: string): string | undefined => open[key(scope, place)],
  set(scope: string, place: string, ref: string): void {
    open[key(scope, place)] = ref;
  },
};
