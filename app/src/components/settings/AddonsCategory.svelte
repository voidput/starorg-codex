<script lang="ts">
  /**
   * Settings > Add-ons (docs/plans/specs/v2-content-packs.md section 5, decision 1):
   * what runs in the app and what was added to it. The page lists the plugins, the packs (data
   * only: sounds, looks, panels) and Export a pack; a plugin chosen in the rail shows alone.
   */
  import PluginsSection from '@/components/settings/PluginsSection.svelte';
  import PluginPage from '@/components/settings/plugins/PluginPage.svelte';
  import PluginConfirms from '@/components/settings/plugins/PluginConfirms.svelte';
  import PluginReviewDialog from '@/components/settings/plugins/PluginReviewDialog.svelte';
  import PacksSection from '@/components/settings/packs/PacksSection.svelte';
  import PackExportCard from '@/components/settings/packs/PackExportCard.svelte';
  import { settingsNav } from '@/lib/settingsNav.svelte';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';

  // Another plugin, or back to the list: a setup that was started and not finished is over, and
  // the last refusal was about something else.
  let last = settingsNav.plugin;
  $effect(() => {
    const now = settingsNav.plugin;
    if (now === last) return;
    last = now;
    pluginSwitch.error = null;
    pluginPackages.error = null;
    if (pluginSwitch.settingUp !== now) pluginSwitch.settingUp = null;
  });
</script>

{#if settingsNav.plugin}
  {#key settingsNav.plugin}<PluginPage id={settingsNav.plugin} />{/key}
{:else}
  <PluginsSection />
  <PacksSection />
  <PackExportCard />
{/if}
<PluginConfirms />
<PluginReviewDialog />
