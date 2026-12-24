<script lang="ts">
  /**
   * What stands in for a plugin's part of the app while the plugin is off: one compact row, "<name>
   * is off.", an optional line about what this place needs it for, and "Turn it on in Settings",
   * which opens Settings > Add-ons at the plugin, flashes it and focuses its switch.
   *
   * The caller decides when: `plugins.phase(id) === 'off'` (lib/stores/plugins.svelte.ts), and
   * nothing at all while that is `loading`. For a plugin that is not in this version (an old link
   * to its page) it says that, and the link goes to its row, which has the reason.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { pluginAnchor } from '@/lib/plugins';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { app } from '@/lib/stores/app.svelte';

  let { plugin, name, text = '' }: { plugin: string; name: string; text?: string } = $props();

  const gone = $derived(plugins.phase(plugin) === 'unavailable');

  function open() {
    app.settingsSection = pluginAnchor(plugin);
    app.go('settings');
  }
</script>

<div class="bg-card flex flex-wrap items-center gap-x-3 gap-y-1 rounded-lg border px-3 py-2 text-[13px]" data-plugin-off={plugin}>
  <p class="min-w-0 flex-1 basis-60"><span class="font-medium">{name} is {gone ? 'not in this version' : 'off'}.</span>{#if text && !gone}{' '}<span class="text-muted-foreground">{text}</span>{/if}</p>
  <Button variant="link" size="sm" class="px-0 pointer-coarse:min-h-11" aria-label={gone ? `${name} in Settings` : `Turn on ${name} in Settings`} onclick={open}>{gone ? 'See it in Settings' : 'Turn it on in Settings'} <ArrowRight aria-hidden="true" /></Button>
</div>
