<script lang="ts">
  /**
   * Cockpit > Designer (docs/plans/specs/v2-panel-designer.md 5, decision 1): make your own panels,
   * looks and screen designs. Three tabs: Panels (the panel editor), Looks (the look editor),
   * Screens (designs: pages of panels per screen shape, input kind and look; 5.4). A design is
   * shown live on Cockpit > Cockpit view or the display window.
   *
   * Deep links for renders: `?screen=tele-designer&dtab=panels|looks|screens&dedit=<id>|new`.
   */
  import Boxes from '@lucide/svelte/icons/boxes';
  import Palette from '@lucide/svelte/icons/palette';
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import DzTabs from '@/components/designer/DzTabs.svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import PanelsTab from '@/components/designer/PanelsTab.svelte';
  import LooksTab from '@/components/designer/LooksTab.svelte';
  import ScreensTab from '@/components/designer/ScreensTab.svelte';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import { TELEMETRY_PLUGIN } from '@/lib/plugins';
  import { telemetryOffText } from '@/lib/cockpitOff';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import '@/components/designer/designer.css';

  type Tab = 'panels' | 'looks' | 'screens';
  const params = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search);
  const want = params.get('dtab');
  // Screens > Edit: that design, in the Screens tab.
  const asked = designer.editNext;
  designer.editNext = null;
  let tab = $state<Tab>(asked ? 'screens' : want === 'looks' || want === 'screens' ? want : 'panels');
  const edit = params.get('dedit');

  designer.ensure();
  $effect(() => designer.watchLocalPacks());

  /** Another tab: an editor with unsaved edits asks first (the app's unsaved-changes dialog). */
  function switchTab(t: Tab) {
    if (t === tab) return;
    if (app.draft) app.pending = { kind: 'leave', what: `open ${t[0]!.toUpperCase()}${t.slice(1)}`, proceed: () => (tab = t) };
    else tab = t;
  }
</script>

<div class="dz grid max-w-[1600px] gap-3">
  <DzTabs
    idBase="dz-main"
    label="Designer"
    value={tab}
    onselect={switchTab}
    tabs={[
      { id: 'panels', label: 'Panels', icon: Boxes },
      { id: 'looks', label: 'Looks', icon: Palette },
      { id: 'screens', label: 'Screens', icon: MonitorSmartphone },
    ]}
  />
  {#if telemetry.status && !telemetry.enabled}<PluginOff plugin={TELEMETRY_PLUGIN} name="Live telemetry" text={telemetryOffText('tele-designer')} />{/if}
  <DesignerFileNotice />
  <div id="dz-main-panel" role="tabpanel" aria-labelledby="dz-main-tab-{tab}">
    {#if tab === 'panels'}
      <PanelsTab initial={want === 'panels' || !want ? edit : null} />
    {:else if tab === 'looks'}
      <LooksTab initial={want === 'looks' ? edit : null} />
    {:else}
      <ScreensTab initial={asked ?? (want === 'screens' ? edit : null)} />
    {/if}
  </div>
</div>
