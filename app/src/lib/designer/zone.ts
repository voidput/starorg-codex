/**
 * Times of day in a drawing: this PC's zone, or UTC in what `design_picture` hands to an assistant,
 * which must not say where the player lives. Set around the drawing (PictureHost.svelte), read by
 * every element that writes a number or a time.
 */
import { getContext, setContext } from 'svelte';

const KEY = 'cockpit-utc';

/** Everything drawn inside this component writes its times in UTC. */
export const drawInUtc = (): void => void setContext(KEY, true);

/** Whether this element's times are in UTC (called while the component starts). */
export const inUtc = (): boolean => getContext(KEY) === true;
