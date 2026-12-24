<script lang="ts">
  /**
   * Settings > Add-ons (docs/plans/specs/v2-content-packs.md section 5, decision 1):
   * what runs in the app and what was added to it. Plugins (the built-in ones, PluginsSection.svelte),
   * Packs (data only: sounds, looks, panels) and Export a pack.
   */
  import PluginsSection from '@/components/settings/PluginsSection.svelte';
  import PacksSection from '@/components/settings/packs/PacksSection.svelte';
  import PackExportCard from '@/components/settings/packs/PackExportCard.svelte';
</script>

<PluginsSection />
<PacksSection />
<PackExportCard />
