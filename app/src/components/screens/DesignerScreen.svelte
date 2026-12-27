<script lang="ts">
  /**
   * Overlays & screens > Designer (docs/plans/specs/v2-panel-designer.md 5, decision 1): make your own panels,
   * looks, screen designs and stream overlays. Five tabs: Panels (the panel editor), Looks (the look editor),
   * Screens (designs: pages of panels per screen shape, input kind and look; 5.4), Overlays (whole stream overlays; docs/plans/specs/overlay-designer.md), Alerts (id `notifications`: alerts and their sounds, the settings of Live telemetry, the same
   * ones as under Settings > Add-ons). A design is
   * shown live on Cockpit view or the display window.
   *
   * The tabs sit under the steps strip (components/shell/FlowStrip.svelte), which is the first level:
   * Make shows Panels, Looks and Alerts, Arrange shows Screens and Overlays (lib/designer/flow.ts).
   *
   * Deep links for renders: `?screen=tele-designer&dtab=panels|looks|screens|overlays|notifications&dedit=<id>|new`.
   */
  import Boxes from '@lucide/svelte/icons/boxes';
  import Palette from '@lucide/svelte/icons/palette';
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import Layers from '@lucide/svelte/icons/layers';
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import DzTabs from '@/components/designer/DzTabs.svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import PanelsTab from '@/components/designer/PanelsTab.svelte';
  import LooksTab from '@/components/designer/LooksTab.svelte';
  import ScreensTab from '@/components/designer/ScreensTab.svelte';
  import OverlaysTab from '@/components/designer/OverlaysTab.svelte';
  import TelemetryAlertsSection from '@/components/settings/TelemetryAlertsSection.svelte';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import { TELEMETRY_PLUGIN } from '@/lib/plugins';
  import { telemetryOffText } from '@/lib/cockpitOff';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { isOverlaySlot } from '@/lib/designer/overlayDesigns';
  import { designer } from '@/lib/designer/store.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { flow, startTab, stepOfTab, tabsOfStep, type DesignerTab } from '@/lib/designer/flow.svelte';
  import '@/components/designer/designer.css';

  type Tab = DesignerTab;
  const TABS: { id: Tab; label: string; icon: typeof Boxes }[] = [
    { id: 'panels', label: 'Panels', icon: Boxes },
    { id: 'looks', label: 'Looks', icon: Palette },
    { id: 'notifications', label: 'Alerts', icon: Volume2 },
    { id: 'screens', label: 'Screens', icon: MonitorSmartphone },
    { id: 'overlays', label: 'Overlays', icon: Layers },
  ];
  const params = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search);
  const want = params.get('dtab');
  // Screens > Edit: that design, in the Screens tab.
  const asked = designer.editNext;
  designer.editNext = null;
  // The steps strip asked for a tab on the way here (lib/designer/flow.svelte.ts).
  const stepAsk = flow.ask;
  flow.ask = null;
  let tab = $state<Tab>(startTab({ ask: stepAsk, editNext: asked, newOverlay: isOverlaySlot(asked) && !designer.designs.some((d) => d.id === asked), dtab: want }));
  const edit = params.get('dedit');
  // The steps strip above is the first level; this row shows only the tabs of the open step.
  const step = $derived(stepOfTab(tab));
  const shown = $derived(tabsOfStep(step).map((id) => TABS.find((x) => x.id === id)!));

  designer.ensure();
  $effect(() => designer.watchLocalPacks());

  /** Another tab: an editor with unsaved edits asks first (the app's unsaved-changes dialog). */
  function switchTab(t: Tab) {
    if (t === tab) return;
    if (app.draft) app.pending = { kind: 'leave', what: `open ${TABS.find((x) => x.id === t)!.label}`, proceed: () => (tab = t) };
    else tab = t;
  }
  // The strip shows the open tab's step, and asks for a tab while this page is open.
  $effect(() => {
    flow.tab = tab;
    flow.last[stepOfTab(tab)] = tab;
  });
  $effect(() => {
    const t = flow.ask;
    if (!t) return;
    flow.ask = null;
    switchTab(t);
  });
  /** Asked to open an overlay while the Designer is open already (Build on screen's Open in editor): its tab, which takes it. */
  $effect(() => {
    const next = designer.editNext;
    if (!isOverlaySlot(next) || tab === 'overlays') return;
    if (app.draft) designer.editNext = null;
    else tab = 'overlays';
  });
</script>

<div class="dz grid max-w-[1600px] gap-3">
  <DzTabs
    idBase="dz-main"
    label={step === 'make' ? 'Make' : 'Arrange'}
    value={tab}
    onselect={switchTab}
    tabs={shown}
  />
  {#if telemetry.status && !telemetry.enabled}<PluginOff plugin={TELEMETRY_PLUGIN} name="Live telemetry" text={tab === 'notifications' ? 'Alerts and their sounds come from it.' : telemetryOffText('tele-designer')} />{/if}
  <DesignerFileNotice />
  <div id="dz-main-panel" role="tabpanel" aria-labelledby="dz-main-tab-{tab}">
    {#if tab === 'panels'}
      <PanelsTab initial={want === 'panels' || !want ? edit : null} />
    {:else if tab === 'looks'}
      <LooksTab initial={want === 'looks' ? edit : null} />
    {:else if tab === 'overlays'}
      <OverlaysTab initial={isOverlaySlot(asked) ? asked : want === 'overlays' ? edit : null} />
    {:else if tab === 'notifications'}
      {#if telemetry.enabled}<div class="bg-card rounded-lg border px-4 py-3"><TelemetryAlertsSection enabled page /></div>{/if}
    {:else}
      <ScreensTab initial={asked ?? (want === 'screens' ? edit : null)} />
    {/if}
  </div>
</div>
