<script lang="ts">
  /**
   * A plugin's options: its own extra switches under its main one (the `bool` fields of its
   * manifest's `[settings]`; docs/plans/specs/v2-plugin-host.md, "Options"). One row each, kept by
   * the app (`[plugins."<id>"]` in config.toml); a change never starts or stops the plugin.
   * An option that asks first (lib/stores/pluginSwitch.svelte.ts, `optionAsk`) shows on while its
   * question is open. A choice (an `enum` field, `choices`) is a row with a select instead.
   */
  import SelectField from '@/components/common/SelectField.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { pluginAnchor } from '@/lib/plugins';
  import { pluginSwitch } from '@/lib/stores/pluginSwitch.svelte';

  let { p }: { p: PluginInfo } = $props();
  const rows = $derived(Array.isArray(p.options) ? p.options : []);
</script>

<div class="grid gap-2" data-plugin-options={p.id}>
  {#each rows as o, i (o.key)}
    {@const asking = pluginSwitch.optionAsk?.id === p.id && pluginSwitch.optionAsk.key === o.key}
    <div id="{pluginAnchor(p.id)}-{o.key}" class="scroll-mt-4" data-setting-row>
      {#if Array.isArray(o.choices) && o.choices.length}
        <div class="flex items-start justify-between gap-3">
          <div class="grid min-w-0 gap-0.5">
            <label class="text-[13px] font-medium" for="{pluginAnchor(p.id)}-{o.key}-choice">{o.label}</label>
            {#if o.help}<p class="text-muted-foreground text-[12px]">{o.help}</p>{/if}
          </div>
          <SelectField
            id="{pluginAnchor(p.id)}-{o.key}-choice"
            ariaLabel={o.label}
            options={o.choices.map((c) => ({ id: c, label: c }))}
            value={o.value ?? null}
            disabled={pluginSwitch.busy.has(`${p.id}#${o.key}`)}
            onchange={(v) => void pluginSwitch.setChoice(p, o.key, v)}
          />
        </div>
      {:else}
      {#if o.own && !rows[i - 1]?.own}<p class="text-muted-foreground mb-2 border-t pt-2.5 text-[12px]">The plugin's own switches. The words are its maker's.</p>{/if}
      <SwitchRow
        id="{pluginAnchor(p.id)}-{o.key}-switch"
        label={o.label}
        hint={o.help}
        checked={o.on || asking}
        disabled={pluginSwitch.busy.has(`${p.id}#${o.key}`)}
        onchange={(v) => void pluginSwitch.setOption(p, o.key, v)}
      />
      {/if}
    </div>
  {/each}
</div>
