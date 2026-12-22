/**
 * The on-foot actions' icons (FootPad.svelte's lenses and buttons, the quick bar's on-foot set):
 * Mobiglas, Flashlight, Helmet, Starmap, Visor wipe, Inventory. The name is always shown beside.
 */
import Backpack from '@lucide/svelte/icons/backpack';
import Droplets from '@lucide/svelte/icons/droplets';
import Flashlight from '@lucide/svelte/icons/flashlight';
import HardHat from '@lucide/svelte/icons/hard-hat';
import MapIcon from '@lucide/svelte/icons/map';
import Smartphone from '@lucide/svelte/icons/smartphone';
import type { Component } from 'svelte';

export type FootIcon = Component<{ class?: string; 'aria-hidden'?: 'true' | boolean }>;

export const FOOT_ICON: Readonly<Record<string, FootIcon>> = {
  mobiglas: Smartphone,
  toggle_flashlight: Flashlight,
  toggleEquipHelmet: HardHat,
  v_starmap: MapIcon,
  visor_wipe: Droplets,
  pc_pit_inventory: Backpack,
};
