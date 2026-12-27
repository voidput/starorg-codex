<script lang="ts">
  /** The header of a team part: its label, how many, and the link as a lamp with its word. */
  import { linkView, type TeamFeed } from '@/lib/designer/team';
  import TeamLamp from './TeamLamp.svelte';

  let { label, count = '', feed }: { label: string; count?: string; feed: TeamFeed } = $props();
  const link = $derived(linkView(feed));
</script>

<div class="cp-tm-head">
  <span class="cp-tm-title">{label}</span>
  {#if count}<span class="cp-tm-count">{count}</span>{/if}
  {#if link}<span class="cp-tm-link"><TeamLamp shape={link.lamp} />{link.word}</span>{/if}
</div>
