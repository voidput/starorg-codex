<script lang="ts">
  /** A text of the host with `names` in back quotes, drawn as code. */
  import { codeParts } from '@/lib/pluginPackages';

  let { text }: { text: string } = $props();
</script>

{#each codeParts(text) as p, i (i)}{#if p.code}<code class="mono break-all">{p.text}</code>{:else}{p.text}{/if}{/each}
