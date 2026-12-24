<script lang="ts" module>
  import IAlarmClock from '@lucide/svelte/icons/alarm-clock';
  import IArrowDown from '@lucide/svelte/icons/arrow-down';
  import IArrowLeft from '@lucide/svelte/icons/arrow-left';
  import IArrowRight from '@lucide/svelte/icons/arrow-right';
  import IArrowUp from '@lucide/svelte/icons/arrow-up';
  import IBell from '@lucide/svelte/icons/bell';
  import IBellOff from '@lucide/svelte/icons/bell-off';
  import IBomb from '@lucide/svelte/icons/bomb';
  import ICircleAlert from '@lucide/svelte/icons/circle-alert';
  import ICircleCheck from '@lucide/svelte/icons/circle-check';
  import ICircleDot from '@lucide/svelte/icons/circle-dot';
  import ICircleX from '@lucide/svelte/icons/circle-x';
  import IClock from '@lucide/svelte/icons/clock';
  import ICpu from '@lucide/svelte/icons/cpu';
  import ICrosshair from '@lucide/svelte/icons/crosshair';
  import IDroplets from '@lucide/svelte/icons/droplets';
  import IEye from '@lucide/svelte/icons/eye';
  import IEyeOff from '@lucide/svelte/icons/eye-off';
  import IFlag from '@lucide/svelte/icons/flag';
  import IFlashlight from '@lucide/svelte/icons/flashlight';
  import IGauge from '@lucide/svelte/icons/gauge';
  import IGem from '@lucide/svelte/icons/gem';
  import IGlobe from '@lucide/svelte/icons/globe';
  import IHammer from '@lucide/svelte/icons/hammer';
  import IHardHat from '@lucide/svelte/icons/hard-hat';
  import IHeart from '@lucide/svelte/icons/heart';
  import IInfo from '@lucide/svelte/icons/info';
  import ILifeBuoy from '@lucide/svelte/icons/life-buoy';
  import ILocateFixed from '@lucide/svelte/icons/locate-fixed';
  import IMap from '@lucide/svelte/icons/map';
  import IMapPin from '@lucide/svelte/icons/map-pin';
  import IPackage from '@lucide/svelte/icons/package';
  import IPickaxe from '@lucide/svelte/icons/pickaxe';
  import IPlug from '@lucide/svelte/icons/plug';
  import IPower from '@lucide/svelte/icons/power';
  import IRadio from '@lucide/svelte/icons/radio';
  import IRocket from '@lucide/svelte/icons/rocket';
  import IScanSearch from '@lucide/svelte/icons/scan-search';
  import IShieldAlert from '@lucide/svelte/icons/shield-alert';
  import IShieldCheck from '@lucide/svelte/icons/shield-check';
  import ISparkles from '@lucide/svelte/icons/sparkles';
  import IStar from '@lucide/svelte/icons/star';
  import ISwords from '@lucide/svelte/icons/swords';
  import ITimer from '@lucide/svelte/icons/timer';
  import ITriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import IUnplug from '@lucide/svelte/icons/unplug';
  import IVolume2 from '@lucide/svelte/icons/volume-2';
  import IVolumeX from '@lucide/svelte/icons/volume-x';
  import IWrench from '@lucide/svelte/icons/wrench';
  import IZap from '@lucide/svelte/icons/zap';
  import ITarget from '@lucide/svelte/icons/target';
  import IAnchor from '@lucide/svelte/icons/anchor';
  import IDoorOpen from '@lucide/svelte/icons/door-open';
  import IDoorClosed from '@lucide/svelte/icons/door-closed';
  import ILock from '@lucide/svelte/icons/lock';
  import ILockOpen from '@lucide/svelte/icons/lock-open';
  import IRadar from '@lucide/svelte/icons/radar';
  import IOrbit from '@lucide/svelte/icons/orbit';
  import IPlane from '@lucide/svelte/icons/plane';
  import IPlaneLanding from '@lucide/svelte/icons/plane-landing';
  import ILightbulb from '@lucide/svelte/icons/lightbulb';
  import IShield from '@lucide/svelte/icons/shield';
  import ISlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import IActivity from '@lucide/svelte/icons/activity';
  import IFuel from '@lucide/svelte/icons/fuel';
  import IBatteryCharging from '@lucide/svelte/icons/battery-charging';
  import IWaypoints from '@lucide/svelte/icons/waypoints';
  import IScan from '@lucide/svelte/icons/scan';
  import IRadiation from '@lucide/svelte/icons/radiation';
  import IWind from '@lucide/svelte/icons/wind';
  import IThermometer from '@lucide/svelte/icons/thermometer';
  import IUsers from '@lucide/svelte/icons/users';
  import IHand from '@lucide/svelte/icons/hand';
  import INavigation from '@lucide/svelte/icons/navigation';
  import ISatelliteDish from '@lucide/svelte/icons/satellite-dish';
  import IRecycle from '@lucide/svelte/icons/recycle';
  import IMove3d from '@lucide/svelte/icons/move-3d';
  import ICompass from '@lucide/svelte/icons/compass';
  import ILayers from '@lucide/svelte/icons/layers';
  import ISmartphone from '@lucide/svelte/icons/smartphone';
  import IBackpack from '@lucide/svelte/icons/backpack';
  import IFan from '@lucide/svelte/icons/fan';
  import IMegaphone from '@lucide/svelte/icons/megaphone';
  import ITowerControl from '@lucide/svelte/icons/tower-control';
  import IFocus from '@lucide/svelte/icons/focus';
  import IRefreshCw from '@lucide/svelte/icons/refresh-cw';
  import IChevronLeft from '@lucide/svelte/icons/chevron-left';
  import IChevronRight from '@lucide/svelte/icons/chevron-right';
  import IMinus from '@lucide/svelte/icons/minus';
  import IPlus from '@lucide/svelte/icons/plus';
  import type { Component } from 'svelte';
  import type { IconName } from '@/lib/designer/panel';

  const ICON = {
    'alarm-clock': IAlarmClock,
    'arrow-down': IArrowDown,
    'arrow-left': IArrowLeft,
    'arrow-right': IArrowRight,
    'arrow-up': IArrowUp,
    'bell': IBell,
    'bell-off': IBellOff,
    'bomb': IBomb,
    'circle-alert': ICircleAlert,
    'circle-check': ICircleCheck,
    'circle-dot': ICircleDot,
    'circle-x': ICircleX,
    'clock': IClock,
    'cpu': ICpu,
    'crosshair': ICrosshair,
    'droplets': IDroplets,
    'eye': IEye,
    'eye-off': IEyeOff,
    'flag': IFlag,
    'flashlight': IFlashlight,
    'gauge': IGauge,
    'gem': IGem,
    'globe': IGlobe,
    'hammer': IHammer,
    'hard-hat': IHardHat,
    'heart': IHeart,
    'info': IInfo,
    'life-buoy': ILifeBuoy,
    'locate-fixed': ILocateFixed,
    'map': IMap,
    'map-pin': IMapPin,
    'package': IPackage,
    'pickaxe': IPickaxe,
    'plug': IPlug,
    'power': IPower,
    'radio': IRadio,
    'rocket': IRocket,
    'scan-search': IScanSearch,
    'shield-alert': IShieldAlert,
    'shield-check': IShieldCheck,
    'sparkles': ISparkles,
    'star': IStar,
    'swords': ISwords,
    'timer': ITimer,
    'triangle-alert': ITriangleAlert,
    'unplug': IUnplug,
    'volume-2': IVolume2,
    'volume-x': IVolumeX,
    'wrench': IWrench,
    'zap': IZap,
    'target': ITarget,
    'anchor': IAnchor,
    'door-open': IDoorOpen,
    'door-closed': IDoorClosed,
    'lock': ILock,
    'lock-open': ILockOpen,
    'radar': IRadar,
    'orbit': IOrbit,
    'plane': IPlane,
    'plane-landing': IPlaneLanding,
    'lightbulb': ILightbulb,
    'shield': IShield,
    'sliders-horizontal': ISlidersHorizontal,
    'activity': IActivity,
    'fuel': IFuel,
    'battery-charging': IBatteryCharging,
    'waypoints': IWaypoints,
    'scan': IScan,
    'radiation': IRadiation,
    'wind': IWind,
    'thermometer': IThermometer,
    'users': IUsers,
    'hand': IHand,
    'navigation': INavigation,
    'satellite-dish': ISatelliteDish,
    'recycle': IRecycle,
    'move-3d': IMove3d,
    'compass': ICompass,
    'layers': ILayers,
    'smartphone': ISmartphone,
    'backpack': IBackpack,
    'fan': IFan,
    'megaphone': IMegaphone,
    'tower-control': ITowerControl,
    'focus': IFocus,
    'refresh-cw': IRefreshCw,
    'chevron-left': IChevronLeft,
    'chevron-right': IChevronRight,
    'minus': IMinus,
    'plus': IPlus,
  } as const;

  /** The icon a name stands for, for a part that draws it itself (ButtonElement); null for none. */
  export function iconOf(name: IconName | undefined): Component<{ class?: string; 'aria-hidden'?: 'true' | boolean }> | null {
    return name && Object.hasOwn(ICON, name) ? ICON[name] : null;
  }
</script>

<script lang="ts">
  /** A panel icon by its allowlisted name (lib/designer/panel.ts ICONS): a file never brings one. */
  let { name, class: klass = '' }: { name: IconName; class?: string } = $props();
  const Icon = $derived(iconOf(name));
</script>

{#if Icon}<Icon class={klass} aria-hidden="true" />{/if}
