<script lang="ts">
  /**
   * A plugin's options: its own extra switches under its main one (the `bool` fields of its
   * manifest's `[settings]`; docs/plans/specs/v2-plugin-host.md, "Options"). One row each, kept by
   * the app (`[plugins."<id>"]` in config.toml); a change never starts or stops the plugin.
   * An option that asks first (lib/stores/pluginSwitch.svelte.ts, `optionAsk`) shows on while its
   * question is open.
   */
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { pluginAnchor } from '@/lib/plugins';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';

  let { p }: { p: PluginInfo } = $props();
  const rows = $derived(Array.isArray(p.options) ? p.options : []);
</script>

<div class="grid gap-2" data-plugin-options={p.id}>
  {#each rows as o (o.key)}
    {@const asking = pluginSwitch.optionAsk?.id === p.id && pluginSwitch.optionAsk.key === o.key}
    <div id="{pluginAnchor(p.id)}-{o.key}" class="scroll-mt-4" data-setting-row>
      <SwitchRow
        id="{pluginAnchor(p.id)}-{o.key}-switch"
        label={o.label}
        hint={o.help}
        checked={o.on || asking}
        disabled={pluginSwitch.busy.has(`${p.id}#${o.key}`)}
        onchange={(v) => void pluginSwitch.setOption(p, o.key, v)}
      />
    </div>
  {/each}
</div>
