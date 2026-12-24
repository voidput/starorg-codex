<script lang="ts">
  /**
   * Settings > Add-ons (docs/plans/specs/v2-content-packs.md section 5, decision 1): what was
   * added to the app. Packs (data only: sounds, looks, panels) and Export a pack; the Plugins
   * list sits beside them as its own section.
   */
  import PacksSection from '@/components/settings/packs/PacksSection.svelte';
  import PackExportCard from '@/components/settings/packs/PackExportCard.svelte';
</script>

<PacksSection />
<PackExportCard />
