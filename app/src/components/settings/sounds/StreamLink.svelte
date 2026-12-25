<script lang="ts">
  /** Beside a sound the stream has of its own: says so, with a button that makes it follow this PC again. */
  import Link2 from '@lucide/svelte/icons/link-2';
  import { Button } from '@/components/ui/button';
  import ToneBadge from '@/components/common/ToneBadge.svelte';

  let { name, stream = false, disabled = false, onlink }: { /** What it is, for screen readers. */ name: string; /** Shown while editing the stream. */ stream?: boolean; disabled?: boolean; onlink: () => void } = $props();
</script>

<span class="inline-flex items-center gap-1" data-stream-apart>
  <ToneBadge tone="muted" label={stream ? 'Stream only' : 'Different on stream'} />
  <Button variant="ghost" size="xs" class="pointer-coarse:h-11 pointer-coarse:min-w-11" {disabled} aria-label="Link again: the stream plays what this PC plays for {name}" title="The stream plays what this PC plays again" onclick={onlink}><Link2 aria-hidden="true" /> Link again</Button>
</span>
